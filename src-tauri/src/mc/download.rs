//! Generic, cancellable, checksum-verified download engine used by every part
//! of NOCTURNE that fetches files (versions, libraries, assets, mods, Java).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use serde::Serialize;
use tauri::AppHandle;
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;

use crate::error::{AppError, Result};
use crate::progress::{self, Progress};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    pub url: String,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub dest: PathBuf,
    pub label: String,
}

impl DownloadItem {
    pub fn new(url: impl Into<String>, dest: PathBuf, label: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            sha1: None,
            size: None,
            dest,
            label: label.into(),
        }
    }

    pub fn with_sha1(mut self, sha1: Option<String>) -> Self {
        self.sha1 = sha1;
        self
    }

    pub fn with_size(mut self, size: Option<u64>) -> Self {
        self.size = size;
        self
    }
}

#[derive(Debug, Clone)]
pub struct DownloadOpts {
    pub task_id: String,
    pub kind: String,
    pub concurrency: usize,
    pub retries: u32,
}

impl DownloadOpts {
    pub fn new(task_id: &str, kind: &str) -> Self {
        Self {
            task_id: task_id.to_string(),
            kind: kind.to_string(),
            concurrency: 6,
            retries: 3,
        }
    }
}

pub async fn sha1_of_file(path: &Path) -> Result<String> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<String> {
        use sha1::{Digest, Sha1};
        use std::io::Read;
        let mut file = std::fs::File::open(&path)?;
        let mut hasher = Sha1::new();
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            let read = file.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        Ok(hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>())
    })
    .await
    .map_err(|e| AppError::msg(format!("Hashing failed: {e}")))?
}

/// Returns true when the file exists and matches the expected size (fast check).
async fn already_present(item: &DownloadItem) -> bool {
    let Ok(meta) = std::fs::metadata(&item.dest) else {
        return false;
    };
    if meta.len() == 0 {
        return false;
    }
    match item.size {
        Some(size) => meta.len() == size,
        None => true,
    }
}

async fn try_download(client: &reqwest::Client, item: &DownloadItem) -> Result<()> {
    if let Some(parent) = item.dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let response = client.get(&item.url).send().await?;
    if !response.status().is_success() {
        return Err(AppError::msg(format!(
            "{}: server returned {}",
            item.label,
            response.status()
        )));
    }
    let partial = item.dest.with_extension("part");
    {
        let mut file = tokio::fs::File::create(&partial).await?;
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
    }
    if let Some(expected) = &item.sha1 {
        let actual = sha1_of_file(&partial).await?;
        if &actual != expected {
            let _ = tokio::fs::remove_file(&partial).await;
            return Err(AppError::msg(format!(
                "{}: checksum mismatch, the file was discarded",
                item.label
            )));
        }
    }
    if item.dest.exists() {
        let _ = tokio::fs::remove_file(&item.dest).await;
    }
    tokio::fs::rename(&partial, &item.dest).await?;
    Ok(())
}

async fn fetch_one(
    client: &reqwest::Client,
    item: &DownloadItem,
    retries: u32,
    cancel: &Arc<AtomicBool>,
) -> Result<()> {
    if already_present(item).await {
        return Ok(());
    }
    let attempts = retries.max(1) + 1;
    let mut last_error = AppError::msg("download did not start");
    for attempt in 1..=attempts {
        if cancel.load(Ordering::SeqCst) {
            return Err(AppError::Cancelled);
        }
        match try_download(client, item).await {
            Ok(()) => return Ok(()),
            Err(err) => {
                last_error = err;
                if attempt < attempts {
                    tokio::time::sleep(Duration::from_millis(400 * attempt as u64)).await;
                }
            }
        }
    }
    Err(last_error)
}

/// Downloads every item, verifying checksums, with bounded concurrency,
/// retries and live progress events. Cancellation is cooperative.
pub async fn download_all(
    app: &AppHandle,
    client: reqwest::Client,
    items: Vec<DownloadItem>,
    opts: DownloadOpts,
    cancel: Arc<AtomicBool>,
) -> Result<()> {
    let total = items.len() as u64;
    let total_bytes: u64 = items.iter().filter_map(|item| item.size).sum();
    let done = Arc::new(AtomicU64::new(0));
    let bytes = Arc::new(AtomicU64::new(0));

    let mut initial = Progress::new(&opts.task_id, &opts.kind, "download");
    initial.total = total;
    initial.total_bytes = total_bytes;
    initial.message = format!("{total} files");
    progress::emit(app, initial);

    let mut ticker_payload = Progress::new(&opts.task_id, &opts.kind, "download");
    ticker_payload.total = total;
    ticker_payload.total_bytes = total_bytes;

    let stop = Arc::new(AtomicBool::new(false));
    let ticker = {
        let app = app.clone();
        let done = done.clone();
        let bytes = bytes.clone();
        let stop = stop.clone();
        tokio::spawn(async move {
            loop {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let mut payload = ticker_payload.clone();
                payload.current = done.load(Ordering::Relaxed);
                payload.bytes = bytes.load(Ordering::Relaxed);
                payload.message = format!(
                    "{} / {} files",
                    payload.current, payload.total
                );
                progress::emit(&app, payload);
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        })
    };

    let semaphore = Arc::new(Semaphore::new(opts.concurrency.max(1)));
    let mut set: tokio::task::JoinSet<Result<()>> = tokio::task::JoinSet::new();

    for item in items {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        let permit = semaphore
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| AppError::msg("The download pool was closed"))?;
        let client = client.clone();
        let retries = opts.retries;
        let cancel_task = cancel.clone();
        let done = done.clone();
        let bytes = bytes.clone();
        set.spawn(async move {
            let _permit = permit;
            let size = item.size.unwrap_or(0);
            let result = fetch_one(&client, &item, retries, &cancel_task).await;
            if result.is_ok() {
                done.fetch_add(1, Ordering::Relaxed);
                bytes.fetch_add(size, Ordering::Relaxed);
            }
            result
        });
    }

    let mut first_error: Option<AppError> = None;
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                if first_error.is_none() {
                    first_error = Some(err);
                }
            }
            Err(err) => {
                if first_error.is_none() {
                    first_error = Some(AppError::msg(format!("A download worker stopped: {err}")));
                }
            }
        }
    }

    stop.store(true, Ordering::Relaxed);
    ticker.abort();

    let mut finished = Progress::new(&opts.task_id, &opts.kind, "download");
    finished.total = total;
    finished.total_bytes = total_bytes;
    finished.current = done.load(Ordering::Relaxed);
    finished.bytes = bytes.load(Ordering::Relaxed);

    if cancel.load(Ordering::SeqCst) {
        finished.failed = true;
        finished.done = true;
        finished.message = "Cancelled".into();
        progress::emit(app, finished);
        return Err(AppError::Cancelled);
    }

    match first_error {
        Some(err) => {
            finished.failed = true;
            finished.done = true;
            finished.message = err.to_string();
            progress::emit(app, finished);
            Err(err)
        }
        None => {
            finished.done = true;
            finished.message = format!("{} files", finished.current);
            progress::emit(app, finished);
            Ok(())
        }
    }
}
