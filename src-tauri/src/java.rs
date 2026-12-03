//! Java detection, probing and installation of the official Mojang runtimes.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::AppHandle;

use crate::error::{AppError, Result};
use crate::mc::download::{download_all, DownloadItem, DownloadOpts};
use crate::paths;
use crate::settings::Settings;

#[cfg(windows)]
pub const JAVA_EXE: &str = "java.exe";
#[cfg(not(windows))]
pub const JAVA_EXE: &str = "java";

const JAVA_RUNTIME_URL: &str =
    "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaInfo {
    pub path: String,
    pub version: String,
    pub major: u32,
    pub vendor: String,
    pub arch: String,
    /// Where the path was found: "settings", "profile", "javatool", "runtime",
    /// "scan" or "manual".
    pub source: String,
}

fn version_major(raw: &str) -> u32 {
    let normalized = raw.trim_start_matches("1.");
    let first = normalized
        .split(['.', '_', '-', '+'])
        .next()
        .unwrap_or_default();
    first.parse::<u32>().unwrap_or_else(|_| {
        if raw.starts_with("1.") {
            raw.split('.').nth(1).and_then(|p| p.parse().ok()).unwrap_or(0)
        } else {
            0
        }
    })
}

pub async fn probe(path: &Path) -> Result<JavaInfo> {
    if !path.exists() {
        return Err(AppError::msg(format!(
            "No Java executable at {}",
            path.display()
        )));
    }
    let mut command = tokio::process::Command::new(path);
    command.arg("-XshowSettings:properties").arg("-version");
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = tokio::time::timeout(std::time::Duration::from_secs(15), command.output())
        .await
        .map_err(|_| AppError::msg("Java did not respond within 15 seconds"))??;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let mut version = String::new();
    let mut vendor = String::new();
    let mut arch = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(value) = trimmed.strip_prefix("java.version =") {
            version = value.trim().to_string();
        } else if let Some(value) = trimmed.strip_prefix("java.vendor =") {
            vendor = value.trim().to_string();
        } else if let Some(value) = trimmed.strip_prefix("os.arch =") {
            arch = value.trim().to_string();
        }
    }
    if version.is_empty() {
        // Fallback for runtimes that do not print the settings block.
        if let Some(start) = text.find("version \"") {
            let rest = &text[start + 9..];
            if let Some(end) = rest.find('"') {
                version = rest[..end].to_string();
            }
        }
    }
    if version.is_empty() {
        return Err(AppError::msg(format!(
            "{} did not report a Java version",
            path.display()
        )));
    }

    Ok(JavaInfo {
        path: path.to_string_lossy().to_string(),
        major: version_major(&version),
        version,
        vendor,
        arch,
        source: "manual".into(),
    })
}

fn push_unique(out: &mut Vec<PathBuf>, candidate: PathBuf) {
    if candidate.exists() && !out.contains(&candidate) {
        out.push(candidate);
    }
}

/// Scans a directory tree (bounded depth) for a Java executable.
fn scan_tree(root: &Path, depth: u32, out: &mut Vec<PathBuf>, budget: &mut u32) {
    if depth == 0 || *budget == 0 {
        return;
    }
    let direct = root.join("bin").join(JAVA_EXE);
    if direct.exists() {
        push_unique(out, direct);
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten().take(64) {
        *budget = budget.saturating_sub(1);
        if *budget == 0 {
            return;
        }
        let path = entry.path();
        if path.is_dir() {
            scan_tree(&path, depth - 1, out, budget);
        }
    }
}

/// Collects every Java executable NOCTURNE knows about, in priority order.
pub fn candidates(app: &AppHandle, settings: &Settings, profile_java: Option<&str>) -> Vec<PathBuf> {
    let mut out = Vec::new();

    for explicit in [profile_java, settings.java_path.as_deref()] {
        if let Some(value) = explicit.filter(|v| !v.trim().is_empty()) {
            let path = PathBuf::from(value);
            if path.is_dir() {
                push_unique(&mut out, path.join("bin").join(JAVA_EXE));
            } else {
                push_unique(&mut out, path);
            }
        }
    }

    if let Ok(home) = std::env::var("JAVA_HOME") {
        if !home.trim().is_empty() {
            push_unique(&mut out, PathBuf::from(home).join("bin").join(JAVA_EXE));
        }
    }

    // Runtimes installed by the official launcher or by NOCTURNE itself.
    if let Ok(mc_root) = paths::minecraft_root(app, settings) {
        let mut budget = 400;
        scan_tree(&mc_root.join("runtime"), 4, &mut out, &mut budget);
    }

    #[cfg(windows)]
    {
        let roots = [
            "C:\\Program Files\\Java",
            "C:\\Program Files\\Eclipse Adoptium",
            "C:\\Program Files\\Microsoft",
            "C:\\Program Files\\BellSoft",
            "C:\\Program Files\\Zulu",
            "C:\\Program Files\\Amazon Corretto",
            "C:\\Program Files (x86)\\Java",
        ];
        for root in roots {
            let mut budget = 200;
            scan_tree(Path::new(root), 3, &mut out, &mut budget);
        }
    }

    #[cfg(not(windows))]
    {
        for root in ["/usr/lib/jvm", "/opt/java"] {
            let mut budget = 200;
            scan_tree(Path::new(root), 3, &mut out, &mut budget);
        }
    }

    out
}

pub async fn detect(app: &AppHandle, settings: &Settings, profile_java: Option<&str>) -> Vec<JavaInfo> {
    let mut found = Vec::new();
    for candidate in candidates(app, settings, profile_java) {
        if found.iter().any(|info: &JavaInfo| info.path == candidate.to_string_lossy()) {
            continue;
        }
        if let Ok(mut info) = probe(&candidate).await {
            if info.vendor.is_empty() {
                info.vendor = "Unknown vendor".into();
            }
            found.push(info);
        }
    }
    found.sort_by(|a, b| b.major.cmp(&a.major));
    found
}

pub fn parse_mc_version(raw: &str) -> Option<(u32, u32, u32)> {
    let cleaned = raw
        .trim()
        .trim_start_matches("v")
        .split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .next()
        .unwrap_or_default();
    let mut parts = cleaned.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    Some((major, minor, patch))
}

/// The Java major version Minecraft needs for a given game version.
pub fn required_major(mc_version: &str) -> u32 {
    match parse_mc_version(mc_version) {
        Some((1, minor, patch)) => {
            if (minor, patch) >= (20, 5) {
                21
            } else if minor >= 18 {
                17
            } else if minor == 17 {
                16
            } else {
                8
            }
        }
        Some((major, ..)) if major >= 26 => 25,
        Some((major, ..)) if major >= 2 => 21,
        _ => 17,
    }
}

/// Uses Mojang's version metadata when available, retaining a version-based
/// fallback for custom profiles and offline launches.
pub async fn required_major_for(
    app: &AppHandle,
    settings: &Settings,
    client: &reqwest::Client,
    mc_version: &str,
) -> u32 {
    let fallback = required_major(mc_version);
    let Ok(chain) = crate::mc::install::resolve_chain(app, settings, client, mc_version).await else {
        return fallback;
    };
    crate::mc::version_json::resolve(&chain)
        .java_version
        .and_then(|java| java.major_version)
        .unwrap_or(fallback)
}

/// Picks the closest runtime that is still new enough: an exact match first,
/// then the smallest newer major, so a machine that only has Java 25 can still
/// run Minecraft 1.21 instead of insisting on exactly Java 21.
pub fn pick_runtime<'a>(runtimes: &'a [JavaInfo], required: u32) -> Option<&'a JavaInfo> {
    runtimes
        .iter()
        .filter(|info| info.major >= required)
        .min_by_key(|info| info.major)
}

/// Installs the official Mojang runtime for the requested Java major version
/// into `<minecraft>/runtime`, exactly where the official launcher keeps it.
pub async fn install_runtime(
    app: &AppHandle,
    settings: &Settings,
    client: &reqwest::Client,
    task_id: &str,
    major: u32,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<PathBuf> {
    let all: serde_json::Value = client.get(JAVA_RUNTIME_URL).send().await?.json().await?;
    let platform = if cfg!(target_arch = "x86_64") {
        "windows-x64"
    } else {
        "windows-x86"
    };
    let platform_node = all
        .get(platform)
        .and_then(|value| value.as_object())
        .ok_or_else(|| {
            AppError::msg("Mojang has no Java runtime published for this platform")
        })?;

    let preferred = match major {
        8 => "jre-legacy",
        16 => "java-runtime-alpha",
        17 => "java-runtime-gamma",
        21 => "java-runtime-delta",
        25 => "java-runtime-epsilon",
        _ => "",
    };

    let mut chosen: Option<(String, String)> = None;
    if let Some(list) = platform_node.get(preferred).and_then(|v| v.as_array()) {
        if let Some(first) = list.first() {
            if let Some(url) = first["manifest"]["url"].as_str() {
                chosen = Some((preferred.to_string(), url.to_string()));
            }
        }
    }
    if chosen.is_none() {
        for (name, value) in platform_node {
            let Some(list) = value.as_array() else { continue };
            let Some(first) = list.first() else { continue };
            let reported = first["version"]["name"].as_str().unwrap_or_default();
            if version_major(reported) == major {
                if let Some(url) = first["manifest"]["url"].as_str() {
                    chosen = Some((name.clone(), url.to_string()));
                    break;
                }
            }
        }
    }
    let (component, manifest_url) = chosen.ok_or_else(|| {
        AppError::msg(format!(
            "Mojang does not publish a Java {major} runtime for this platform"
        ))
    })?;

    let manifest: serde_json::Value = client.get(&manifest_url).send().await?.json().await?;
    let files = manifest["files"]
        .as_object()
        .ok_or_else(|| AppError::msg("The Java runtime manifest was empty"))?;

    let mc_root = paths::minecraft_root(app, settings)?;
    let runtime_root = mc_root
        .join("runtime")
        .join(&component)
        .join(platform)
        .join(&component);

    let mut items = Vec::new();
    for (relative, entry) in files {
        let kind = entry["type"].as_str().unwrap_or("file");
        let target = paths::ensure_within(&runtime_root, Path::new(relative))?;
        match kind {
            "directory" => {
                paths::ensure_dir(&target)?;
            }
            "file" => {
                if let Some(raw) = entry["downloads"]["raw"].as_object() {
                    if let Some(url) = raw.get("url").and_then(|v| v.as_str()) {
                        let item = DownloadItem::new(url, target, relative)
                            .with_sha1(
                                raw.get("sha1")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string()),
                            )
                            .with_size(raw.get("size").and_then(|v| v.as_u64()));
                        items.push(item);
                    }
                }
            }
            // Symbolic links exist for the macOS runtime only.
            _ => {}
        }
    }

    let mut opts = DownloadOpts::new(task_id, "java");
    opts.concurrency = settings.concurrent_downloads;
    opts.retries = settings.download_retries;
    download_all(app, client.clone(), items, opts, cancel).await?;

    let java = runtime_root.join("bin").join(JAVA_EXE);
    if !java.exists() {
        return Err(AppError::msg(
            "The Java runtime finished downloading but the executable is missing",
        ));
    }
    Ok(java)
}



#[cfg(test)]
mod tests {
    use super::{pick_runtime, required_major, JavaInfo};

    fn runtime(major: u32) -> JavaInfo {
        JavaInfo {
            path: format!("C:/java/{major}/bin/java.exe"),
            version: format!("{major}.0"),
            major,
            vendor: "Test".into(),
            arch: "x86_64".into(),
            source: "scan".into(),
        }
    }

    #[test]
    fn chooses_java_from_minecraft_generation() {
        assert_eq!(required_major("1.21.11"), 21);
        assert_eq!(required_major("1.20.4"), 17);
        assert_eq!(required_major("1.16.5"), 8);
        assert_eq!(required_major("26.1"), 25);
    }

    #[test]
    fn picks_the_closest_runtime_that_is_new_enough() {
        let mut runtimes = vec![runtime(8), runtime(21), runtime(25)];
        runtimes.sort_by(|a, b| b.major.cmp(&a.major));
        assert_eq!(pick_runtime(&runtimes, 21).map(|info| info.major), Some(21));
        assert_eq!(pick_runtime(&runtimes, 22).map(|info| info.major), Some(25));
        assert_eq!(pick_runtime(&runtimes, 8).map(|info| info.major), Some(8));
        assert!(pick_runtime(&runtimes, 26).is_none());
    }
}
