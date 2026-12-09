use std::sync::atomic::AtomicU64;

/// Lock-free atomic counters shared between worker threads and any UI (CLI or Desktop).
#[derive(Debug, Default)]
pub struct TransferCounters {
    pub total_files: AtomicU64,
    pub total_bytes: AtomicU64,
    pub files_done: AtomicU64,
    pub files_skipped: AtomicU64,
    pub files_verified: AtomicU64,
    pub bytes_done: AtomicU64,
    pub errors: AtomicU64,
}

/// UI-agnostic progress callback interface implemented by both the CLI and Quick Sync Files GUI.
pub trait ProgressObserver: Send + Sync {
    fn on_phase(&self, phase: &str);
    fn on_start_transfer(&self, label: &str);
}

/// No-op observer for headless/quiet runs.
pub struct NoopObserver;

impl ProgressObserver for NoopObserver {
    fn on_phase(&self, _phase: &str) {}
    fn on_start_transfer(&self, _label: &str) {}
}

/// Formats bytes into a human-readable string (e.g., 1.24 GiB).
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KiB", "MiB", "GiB", "TiB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx + 1 < UNITS.len() {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.2} {}", UNITS[idx])
    }
}

/// Formats throughput in MiB/s or GiB/s.
pub fn format_speed(bytes: u64, secs: f64) -> String {
    if secs <= 0.0001 {
        return "—".to_string();
    }
    let mb_s = (bytes as f64 / (1024.0 * 1024.0)) / secs;
    if mb_s >= 1024.0 {
        format!("{:.2} GiB/s", mb_s / 1024.0)
    } else {
        format!("{mb_s:.2} MiB/s")
    }
}
