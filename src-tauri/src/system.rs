//! Host system facts used by the RAM manager, the status bar and diagnostics.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    pub os: String,
    pub arch: String,
    pub total_ram_mb: u64,
    pub available_ram_mb: u64,
    pub cpu_threads: usize,
    pub app_version: String,
    pub recommended_max_ram_mb: u64,
    pub recommended_min_ram_mb: u64,
}

#[cfg(windows)]
fn memory() -> (u64, u64) {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        dwMemoryLoad: 0,
        ullTotalPhys: 0,
        ullAvailPhys: 0,
        ullTotalPageFile: 0,
        ullAvailPageFile: 0,
        ullTotalVirtual: 0,
        ullAvailVirtual: 0,
        ullAvailExtendedVirtual: 0,
    };
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    if ok != 0 {
        const MB: u64 = 1024 * 1024;
        (status.ullTotalPhys / MB, status.ullAvailPhys / MB)
    } else {
        (8192, 4096)
    }
}

#[cfg(not(windows))]
fn memory() -> (u64, u64) {
    let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let mut total = 8192u64;
    let mut available = 4096u64;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        match (parts.next(), parts.next()) {
            (Some("MemTotal:"), Some(value)) => {
                total = value.parse::<u64>().unwrap_or(total * 1024) / 1024;
            }
            (Some("MemAvailable:"), Some(value)) => {
                available = value.parse::<u64>().unwrap_or(available * 1024) / 1024;
            }
            _ => {}
        }
    }
    (total, available)
}

pub fn info() -> SystemInfo {
    let (total_ram_mb, available_ram_mb) = memory();
    // Half of the machine's memory, but never below 2 GB and never above 16 GB.
    let recommended_max = (total_ram_mb / 2).clamp(2048, 16384);
    SystemInfo {
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        total_ram_mb,
        available_ram_mb,
        cpu_threads: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        recommended_max_ram_mb: recommended_max,
        recommended_min_ram_mb: 1024.min(recommended_max),
    }
}
