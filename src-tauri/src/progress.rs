//! Progress reporting and cancellation for long-running operations.
//!
//! Every install, download, backup or import gets a task id. The frontend
//! subscribes to `nocturne://progress` events and can call `cancel_task`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

pub const PROGRESS_EVENT: &str = "nocturne://progress";
pub const GAME_LOG_EVENT: &str = "nocturne://game-log";
pub const GAME_STATE_EVENT: &str = "nocturne://game-state";
pub const ACCOUNT_EVENT: &str = "nocturne://accounts";

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub task_id: String,
    /// "install" | "download" | "launch" | "backup" | "restore" | "import" | "export" | "java"
    pub kind: String,
    pub phase: String,
    pub message: String,
    pub current: u64,
    pub total: u64,
    pub bytes: u64,
    pub total_bytes: u64,
    pub done: bool,
    pub failed: bool,
}

impl Progress {
    pub fn new(task_id: &str, kind: &str, phase: &str) -> Self {
        Self {
            task_id: task_id.to_string(),
            kind: kind.to_string(),
            phase: phase.to_string(),
            ..Default::default()
        }
    }
}

pub fn emit(app: &AppHandle, progress: Progress) {
    let _ = app.emit(PROGRESS_EVENT, progress);
}

/// Registry of cancellation flags for running tasks.
#[derive(Default)]
pub struct TaskRegistry {
    tasks: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl TaskRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, id: &str) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        lock(&self.tasks).insert(id.to_string(), flag.clone());
        flag
    }

    pub fn cancel(&self, id: &str) {
        if let Some(flag) = lock(&self.tasks).get(id) {
            flag.store(true, Ordering::SeqCst);
        }
    }

    pub fn is_cancelled(&self, id: &str) -> bool {
        lock(&self.tasks)
            .get(id)
            .map(|flag| flag.load(Ordering::SeqCst))
            .unwrap_or(false)
    }

    pub fn finish(&self, id: &str) {
        lock(&self.tasks).remove(id);
    }
}
