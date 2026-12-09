use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use quicksync_core::config::EngineConfig;
use quicksync_core::copier::{run_transfer, TransferSummary};
use quicksync_core::progress::{ProgressObserver, TransferCounters};
use quicksync_core::sync::{run_sync, run_verify, SyncOptions};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

static JOB_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
pub struct TransferManagerState {
    pub cancellations: Mutex<HashMap<u64, Arc<AtomicBool>>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TransferProgressEvent {
    pub job_id: u64,
    pub operation: String,
    pub phase: String,
    pub total_files: u64,
    pub files_done: u64,
    pub total_bytes: u64,
    pub bytes_done: u64,
    pub speed_mib_s: f64,
    pub done: bool,
    pub error: Option<String>,
}

struct TauriObserver {
    phase: Mutex<String>,
}

impl ProgressObserver for TauriObserver {
    fn on_phase(&self, phase: &str) {
        *self.phase.lock().unwrap() = phase.to_string();
    }
    fn on_start_transfer(&self, _label: &str) {}
}

#[tauri::command]
pub fn start_transfer(
    app: AppHandle,
    state: State<'_, TransferManagerState>,
    sources: Vec<String>,
    dest: String,
    is_move: bool,
    verify: bool,
    threads: Option<usize>,
    exclude: Vec<String>,
) -> Result<u64, String> {
    let job_id = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    state.cancellations.lock().unwrap().insert(job_id, Arc::clone(&cancel));

    let op = if is_move { "move" } else { "copy" }.to_string();
    let mut cfg = EngineConfig::default();
    if let Some(t) = threads {
        cfg.threads = t.max(1);
    }
    cfg.verify = verify;
    let cfg = cfg.with_filters(&[], &exclude).map_err(|e| e.to_string())?;

    let src_paths: Vec<PathBuf> = sources.into_iter().map(PathBuf::from).collect();
    let dst_path = PathBuf::from(dest);

    thread::spawn(move || {
        let counters = Arc::new(TransferCounters::default());
        let observer = Arc::new(TauriObserver {
            phase: Mutex::new(format!("Scanning for {op}...")),
        });
        let stop_emitter = Arc::new(AtomicBool::new(false));
        let started = Instant::now();

        let em_app = app.clone();
        let em_counters = Arc::clone(&counters);
        let em_obs = Arc::clone(&observer);
        let em_stop = Arc::clone(&stop_emitter);
        let em_op = op.clone();

        let emitter = thread::spawn(move || {
            while !em_stop.load(Ordering::Relaxed) {
                let bytes_done = em_counters.bytes_done.load(Ordering::Relaxed);
                let elapsed = started.elapsed().as_secs_f64().max(0.001);
                let speed_mib_s = (bytes_done as f64 / (1024.0 * 1024.0)) / elapsed;
                let _ = em_app.emit(
                    "transfer-progress",
                    TransferProgressEvent {
                        job_id,
                        operation: em_op.clone(),
                        phase: em_obs.phase.lock().unwrap().clone(),
                        total_files: em_counters.total_files.load(Ordering::Relaxed),
                        files_done: em_counters.files_done.load(Ordering::Relaxed)
                            + em_counters.files_skipped.load(Ordering::Relaxed),
                        total_bytes: em_counters.total_bytes.load(Ordering::Relaxed),
                        bytes_done,
                        speed_mib_s,
                        done: false,
                        error: None,
                    },
                );
                thread::sleep(Duration::from_millis(80));
            }
        });

        let res: anyhow::Result<TransferSummary> = run_transfer(
            &src_paths,
            &dst_path,
            is_move,
            &cfg,
            Arc::clone(&counters),
            observer.as_ref(),
            Arc::clone(&cancel),
        );

        stop_emitter.store(true, Ordering::Relaxed);
        let _ = emitter.join();

        match res {
            Ok(summary) => {
                let err = if summary.errors.is_empty() {
                    None
                } else {
                    Some(summary.errors.join("; "))
                };
                let _ = app.emit(
                    "transfer-progress",
                    TransferProgressEvent {
                        job_id,
                        operation: op,
                        phase: if summary.instant_rename {
                            "Moved instantly (same volume)".into()
                        } else {
                            format!(
                                "Done ({:.1} MiB/s)",
                                summary.avg_mib_per_sec
                            )
                        },
                        total_files: counters.total_files.load(Ordering::Relaxed).max(summary.files_transferred),
                        files_done: summary.files_transferred + summary.files_skipped,
                        total_bytes: counters.total_bytes.load(Ordering::Relaxed).max(summary.bytes_transferred),
                        bytes_done: summary.bytes_transferred,
                        speed_mib_s: summary.avg_mib_per_sec,
                        done: true,
                        error: err,
                    },
                );
            }
            Err(e) => {
                let _ = app.emit(
                    "transfer-progress",
                    TransferProgressEvent {
                        job_id,
                        operation: op,
                        phase: "Failed".into(),
                        total_files: counters.total_files.load(Ordering::Relaxed),
                        files_done: counters.files_done.load(Ordering::Relaxed),
                        total_bytes: counters.total_bytes.load(Ordering::Relaxed),
                        bytes_done: counters.bytes_done.load(Ordering::Relaxed),
                        speed_mib_s: 0.0,
                        done: true,
                        error: Some(e.to_string()),
                    },
                );
            }
        }
    });

    Ok(job_id)
}

#[tauri::command]
pub fn start_sync(
    app: AppHandle,
    state: State<'_, TransferManagerState>,
    source: String,
    dest: String,
    delete: bool,
    checksum: bool,
    exclude: Vec<String>,
) -> Result<u64, String> {
    let job_id = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    state.cancellations.lock().unwrap().insert(job_id, Arc::clone(&cancel));

    let cfg = EngineConfig::default()
        .with_filters(&[], &exclude)
        .map_err(|e| e.to_string())?;
    let opts = SyncOptions { delete, checksum };

    thread::spawn(move || {
        let counters = Arc::new(TransferCounters::default());
        let observer = Arc::new(TauriObserver {
            phase: Mutex::new("Scanning & comparing trees...".into()),
        });
        let res = run_sync(
            &PathBuf::from(source),
            &PathBuf::from(dest),
            &opts,
            &cfg,
            Arc::clone(&counters),
            observer.as_ref(),
            cancel,
        );
        match res {
            Ok(summary) => {
                let _ = app.emit(
                    "transfer-progress",
                    TransferProgressEvent {
                        job_id,
                        operation: "sync".into(),
                        phase: format!(
                            "Synced {} updated, {} skipped, {} deleted",
                            summary.files_transferred, summary.files_skipped, summary.files_deleted
                        ),
                        total_files: counters.total_files.load(Ordering::Relaxed),
                        files_done: summary.files_transferred + summary.files_skipped,
                        total_bytes: counters.total_bytes.load(Ordering::Relaxed),
                        bytes_done: summary.bytes_transferred,
                        speed_mib_s: summary.avg_mib_per_sec,
                        done: true,
                        error: if summary.errors.is_empty() {
                            None
                        } else {
                            Some(summary.errors.join("; "))
                        },
                    },
                );
            }
            Err(e) => {
                let _ = app.emit(
                    "transfer-progress",
                    TransferProgressEvent {
                        job_id,
                        operation: "sync".into(),
                        phase: "Sync failed".into(),
                        total_files: 0,
                        files_done: 0,
                        total_bytes: 0,
                        bytes_done: 0,
                        speed_mib_s: 0.0,
                        done: true,
                        error: Some(e.to_string()),
                    },
                );
            }
        }
    });

    Ok(job_id)
}

#[tauri::command]
pub fn start_verify(
    app: AppHandle,
    state: State<'_, TransferManagerState>,
    source: String,
    dest: String,
    quick: bool,
) -> Result<u64, String> {
    let job_id = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    state.cancellations.lock().unwrap().insert(job_id, Arc::clone(&cancel));

    thread::spawn(move || {
        let counters = Arc::new(TransferCounters::default());
        let observer = Arc::new(TauriObserver {
            phase: Mutex::new("Verifying integrity...".into()),
        });
        let threads = quicksync_core::platform::default_thread_count();
        let res = run_verify(
            &PathBuf::from(source),
            &PathBuf::from(dest),
            quick,
            threads,
            Arc::clone(&counters),
            observer.as_ref(),
            cancel,
        );
        match res {
            Ok(report) => {
                let _ = app.emit(
                    "transfer-progress",
                    TransferProgressEvent {
                        job_id,
                        operation: "verify".into(),
                        phase: if report.is_ok() {
                            format!("All {}/{} files verified", report.matched, report.files_checked)
                        } else {
                            format!(
                                "{} mismatched, {} missing",
                                report.mismatched.len(),
                                report.missing.len()
                            )
                        },
                        total_files: report.files_checked,
                        files_done: report.files_checked,
                        total_bytes: report.bytes_checked,
                        bytes_done: report.bytes_checked,
                        speed_mib_s: if report.elapsed_secs > 0.001 {
                            (report.bytes_checked as f64 / (1024.0 * 1024.0)) / report.elapsed_secs
                        } else {
                            0.0
                        },
                        done: true,
                        error: if report.is_ok() {
                            None
                        } else {
                            Some("Verification mismatches detected".into())
                        },
                    },
                );
            }
            Err(e) => {
                let _ = app.emit(
                    "transfer-progress",
                    TransferProgressEvent {
                        job_id,
                        operation: "verify".into(),
                        phase: "Verify failed".into(),
                        total_files: 0,
                        files_done: 0,
                        total_bytes: 0,
                        bytes_done: 0,
                        speed_mib_s: 0.0,
                        done: true,
                        error: Some(e.to_string()),
                    },
                );
            }
        }
    });

    Ok(job_id)
}

#[tauri::command]
pub fn cancel_transfer(state: State<'_, TransferManagerState>, job_id: u64) {
    if let Some(flag) = state.cancellations.lock().unwrap().get(&job_id) {
        flag.store(true, Ordering::SeqCst);
    }
}
