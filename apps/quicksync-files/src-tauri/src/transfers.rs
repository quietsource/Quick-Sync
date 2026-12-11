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

/// Moves items to the OS Recycle Bin / Trash in the background with live progress events.
#[tauri::command]
pub fn start_delete(
    app: AppHandle,
    state: State<'_, TransferManagerState>,
    paths: Vec<String>,
) -> Result<u64, String> {
    let job_id = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    state.cancellations.lock().unwrap().insert(job_id, Arc::clone(&cancel));

    thread::spawn(move || {
        let total = paths.len() as u64;
        let mut done = 0u64;
        let mut failed: Vec<String> = Vec::new();

        let _ = app.emit(
            "transfer-progress",
            TransferProgressEvent {
                job_id,
                operation: "delete".into(),
                phase: format!("Moving {total} item(s) to Recycle Bin..."),
                total_files: total,
                files_done: 0,
                total_bytes: total,
                bytes_done: 0,
                speed_mib_s: 0.0,
                done: false,
                error: None,
            },
        );

        for p in paths {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if let Err(e) = trash::delete(&p) {
                failed.push(format!("{p}: {e}"));
            }
            done += 1;
            let _ = app.emit(
                "transfer-progress",
                TransferProgressEvent {
                    job_id,
                    operation: "delete".into(),
                    phase: format!("Moving to Recycle Bin ({done}/{total})..."),
                    total_files: total,
                    files_done: done,
                    total_bytes: total,
                    bytes_done: done,
                    speed_mib_s: 0.0,
                    done: false,
                    error: None,
                },
            );
        }

        let _ = app.emit(
            "transfer-progress",
            TransferProgressEvent {
                job_id,
                operation: "delete".into(),
                phase: if failed.is_empty() {
                    format!("Moved {done} item(s) to Recycle Bin")
                } else {
                    "Some items could not be moved to Recycle Bin".into()
                },
                total_files: total,
                files_done: done,
                total_bytes: total,
                bytes_done: done,
                speed_mib_s: 0.0,
                done: true,
                error: if failed.is_empty() {
                    None
                } else {
                    Some(failed.join("; "))
                },
            },
        );
    });

    Ok(job_id)
}

/// Compresses selected files/folders into a `.zip` archive with live progress events.
#[tauri::command]
pub fn start_compress(
    app: AppHandle,
    state: State<'_, TransferManagerState>,
    sources: Vec<String>,
    dest_zip: String,
) -> Result<u64, String> {
    let job_id = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    state.cancellations.lock().unwrap().insert(job_id, Arc::clone(&cancel));

    thread::spawn(move || {
        let res = (|| -> anyhow::Result<(u64, u64)> {
            use std::fs::File;
            use std::io::{Read, Write};
            use zip::write::SimpleFileOptions;

            // Pre-collect all files to compress
            let mut file_list: Vec<(PathBuf, String, u64)> = Vec::new();
            let mut total_bytes = 0u64;

            for s in &sources {
                let src = PathBuf::from(s);
                if src.is_file() {
                    let name = src.file_name().unwrap_or_default().to_string_lossy().to_string();
                    let sz = std::fs::metadata(&src).map(|m| m.len()).unwrap_or(0);
                    total_bytes += sz;
                    file_list.push((src, name, sz));
                } else if src.is_dir() {
                    let root_name = src.file_name().unwrap_or_default().to_string_lossy().to_string();
                    for entry in walk_dir_simple(&src) {
                        if let Ok(rel) = entry.strip_prefix(&src) {
                            let rel_str = format!(
                                "{}/{}",
                                root_name,
                                rel.to_string_lossy().replace('\\', "/")
                            );
                            let sz = std::fs::metadata(&entry).map(|m| m.len()).unwrap_or(0);
                            total_bytes += sz;
                            file_list.push((entry, rel_str, sz));
                        }
                    }
                }
            }

            let total_files = file_list.len() as u64;
            let zip_file = File::create(&dest_zip)?;
            let mut zip_writer = zip::ZipWriter::new(zip_file);
            let options = SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);

            let mut files_done = 0u64;
            let mut bytes_done = 0u64;
            let mut buf = vec![0u8; 256 * 1024];
            let started = Instant::now();

            for (path, rel_name, _) in file_list {
                if cancel.load(Ordering::Relaxed) {
                    anyhow::bail!("Cancelled");
                }
                zip_writer.start_file(&rel_name, options)?;
                let mut f = File::open(&path)?;
                loop {
                    let n = f.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    zip_writer.write_all(&buf[..n])?;
                    bytes_done += n as u64;
                }
                files_done += 1;
                let elapsed = started.elapsed().as_secs_f64().max(0.001);
                let _ = app.emit(
                    "transfer-progress",
                    TransferProgressEvent {
                        job_id,
                        operation: "compress".into(),
                        phase: format!("Compressing ({files_done}/{total_files})..."),
                        total_files,
                        files_done,
                        total_bytes,
                        bytes_done,
                        speed_mib_s: (bytes_done as f64 / (1024.0 * 1024.0)) / elapsed,
                        done: false,
                        error: None,
                    },
                );
            }
            zip_writer.finish()?;
            Ok((files_done, bytes_done))
        })();

        match res {
            Ok((files_done, bytes_done)) => {
                let _ = app.emit(
                    "transfer-progress",
                    TransferProgressEvent {
                        job_id,
                        operation: "compress".into(),
                        phase: format!("Compressed {files_done} file(s)"),
                        total_files: files_done,
                        files_done,
                        total_bytes: bytes_done,
                        bytes_done,
                        speed_mib_s: 0.0,
                        done: true,
                        error: None,
                    },
                );
            }
            Err(e) => {
                let _ = app.emit(
                    "transfer-progress",
                    TransferProgressEvent {
                        job_id,
                        operation: "compress".into(),
                        phase: "Compression failed".into(),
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

/// Extracts `.zip` (natively with live progress) or `.7z`/`.tar`/`.tar.gz`/`.rar` (via system tar/7z).
#[tauri::command]
pub fn start_extract(
    app: AppHandle,
    state: State<'_, TransferManagerState>,
    archive_path: String,
    dest_dir: String,
) -> Result<u64, String> {
    let job_id = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    state.cancellations.lock().unwrap().insert(job_id, Arc::clone(&cancel));

    thread::spawn(move || {
        let lower = archive_path.to_lowercase();
        let res = (|| -> anyhow::Result<(u64, u64)> {
            std::fs::create_dir_all(&dest_dir)?;
            if lower.ends_with(".zip") {
                let file = std::fs::File::open(&archive_path)?;
                let mut archive = zip::ZipArchive::new(file)?;
                let total_files = archive.len() as u64;
                let mut files_done = 0u64;
                let mut bytes_done = 0u64;
                let started = Instant::now();

                for i in 0..archive.len() {
                    if cancel.load(Ordering::Relaxed) {
                        anyhow::bail!("Cancelled");
                    }
                    let mut entry = archive.by_index(i)?;
                    let Some(enclosed) = entry.enclosed_name() else {
                        continue;
                    };
                    let out_path = PathBuf::from(&dest_dir).join(enclosed);
                    if entry.is_dir() {
                        std::fs::create_dir_all(&out_path)?;
                    } else {
                        if let Some(parent) = out_path.parent() {
                            std::fs::create_dir_all(parent)?;
                        }
                        let mut out_file = std::fs::File::create(&out_path)?;
                        let copied = std::io::copy(&mut entry, &mut out_file)?;
                        bytes_done += copied;
                    }
                    files_done += 1;
                    let elapsed = started.elapsed().as_secs_f64().max(0.001);
                    let _ = app.emit(
                        "transfer-progress",
                        TransferProgressEvent {
                            job_id,
                            operation: "extract".into(),
                            phase: format!("Extracting ({files_done}/{total_files})..."),
                            total_files,
                            files_done,
                            total_bytes: bytes_done,
                            bytes_done,
                            speed_mib_s: (bytes_done as f64 / (1024.0 * 1024.0)) / elapsed,
                            done: false,
                            error: None,
                        },
                    );
                }
                Ok((files_done, bytes_done))
            } else {
                // Fallback to system `tar` (built into Windows 10/11 & Linux) or `7z`
                let _ = app.emit(
                    "transfer-progress",
                    TransferProgressEvent {
                        job_id,
                        operation: "extract".into(),
                        phase: "Extracting archive...".into(),
                        total_files: 1,
                        files_done: 0,
                        total_bytes: 0,
                        bytes_done: 0,
                        speed_mib_s: 0.0,
                        done: false,
                        error: None,
                    },
                );
                let mut tar_cmd = std::process::Command::new("tar");
                tar_cmd.args(["-xf", &archive_path, "-C", &dest_dir]);
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    tar_cmd.creation_flags(0x08000000);
                }
                let status = tar_cmd.status().or_else(|_| {
                    let mut z7 = std::process::Command::new("7z");
                    z7.args(["x", &archive_path, &format!("-o{dest_dir}"), "-y"]);
                    #[cfg(windows)]
                    {
                        use std::os::windows::process::CommandExt;
                        z7.creation_flags(0x08000000);
                    }
                    z7.status()
                })?;
                if !status.success() {
                    anyhow::bail!("Extractor exited with status {status}");
                }
                Ok((1, 0))
            }
        })();

        match res {
            Ok((files_done, bytes_done)) => {
                let _ = app.emit(
                    "transfer-progress",
                    TransferProgressEvent {
                        job_id,
                        operation: "extract".into(),
                        phase: format!("Extracted {files_done} item(s)"),
                        total_files: files_done,
                        files_done,
                        total_bytes: bytes_done,
                        bytes_done,
                        speed_mib_s: 0.0,
                        done: true,
                        error: None,
                    },
                );
            }
            Err(e) => {
                let _ = app.emit(
                    "transfer-progress",
                    TransferProgressEvent {
                        job_id,
                        operation: "extract".into(),
                        phase: "Extraction failed".into(),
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

fn walk_dir_simple(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk_dir_simple(&p));
            } else if p.is_file() {
                out.push(p);
            }
        }
    }
    out
}

/// Empties the OS Recycle Bin / Trash in a background thread with live progress events.
#[tauri::command]
pub fn start_empty_trash(
    app: AppHandle,
    state: State<'_, TransferManagerState>,
) -> Result<u64, String> {
    let job_id = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    state.cancellations.lock().unwrap().insert(job_id, Arc::clone(&cancel));

    thread::spawn(move || {
        let _ = app.emit(
            "transfer-progress",
            TransferProgressEvent {
                job_id,
                operation: "trash".into(),
                phase: "Scanning Recycle Bin...".into(),
                total_files: 0,
                files_done: 0,
                total_bytes: 0,
                bytes_done: 0,
                speed_mib_s: 0.0,
                done: false,
                error: None,
            },
        );

        let items = match trash::os_limited::list() {
            Ok(list) => list,
            Err(e) => {
                let _ = app.emit(
                    "transfer-progress",
                    TransferProgressEvent {
                        job_id,
                        operation: "trash".into(),
                        phase: "Failed to read Recycle Bin".into(),
                        total_files: 0,
                        files_done: 0,
                        total_bytes: 0,
                        bytes_done: 0,
                        speed_mib_s: 0.0,
                        done: true,
                        error: Some(e.to_string()),
                    },
                );
                return;
            }
        };

        let total = items.len() as u64;
        let mut done = 0u64;
        let mut errors = Vec::new();

        for item in items {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if let Err(e) = trash::os_limited::purge_all([item]) {
                errors.push(e.to_string());
            }
            done += 1;
            if done == total || done % 5 == 0 {
                let _ = app.emit(
                    "transfer-progress",
                    TransferProgressEvent {
                        job_id,
                        operation: "trash".into(),
                        phase: format!("Emptying Recycle Bin ({done}/{total})..."),
                        total_files: total,
                        files_done: done,
                        total_bytes: total,
                        bytes_done: done,
                        speed_mib_s: 0.0,
                        done: false,
                        error: None,
                    },
                );
            }
        }

        let _ = app.emit(
            "transfer-progress",
            TransferProgressEvent {
                job_id,
                operation: "trash".into(),
                phase: format!("Emptied {done} item(s) from Recycle Bin"),
                total_files: total,
                files_done: done,
                total_bytes: total,
                bytes_done: done,
                speed_mib_s: 0.0,
                done: true,
                error: if errors.is_empty() {
                    None
                } else {
                    Some(format!("{} item(s) could not be removed", errors.len()))
                },
            },
        );
    });

    Ok(job_id)
}

/// Permanently purges selected Recycle Bin items in a background thread with live progress.
#[tauri::command]
pub fn start_purge_trash(
    app: AppHandle,
    state: State<'_, TransferManagerState>,
    ids: Vec<String>,
) -> Result<u64, String> {
    let job_id = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    state.cancellations.lock().unwrap().insert(job_id, Arc::clone(&cancel));

    thread::spawn(move || {
        let matched: Vec<_> = trash::os_limited::list()
            .unwrap_or_default()
            .into_iter()
            .filter(|it| ids.contains(&it.id.to_string_lossy().to_string()))
            .collect();
        let total = matched.len() as u64;
        let mut done = 0u64;
        for item in matched {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let _ = trash::os_limited::purge_all([item]);
            done += 1;
            let _ = app.emit(
                "transfer-progress",
                TransferProgressEvent {
                    job_id,
                    operation: "trash".into(),
                    phase: format!("Deleting permanently ({done}/{total})..."),
                    total_files: total,
                    files_done: done,
                    total_bytes: total,
                    bytes_done: done,
                    speed_mib_s: 0.0,
                    done: false,
                    error: None,
                },
            );
        }
        let _ = app.emit(
            "transfer-progress",
            TransferProgressEvent {
                job_id,
                operation: "trash".into(),
                phase: format!("Permanently deleted {done} item(s)"),
                total_files: total,
                files_done: done,
                total_bytes: total,
                bytes_done: done,
                speed_mib_s: 0.0,
                done: true,
                error: None,
            },
        );
    });

    Ok(job_id)
}

/// Restores selected Recycle Bin items in a background thread with live progress.
#[tauri::command]
pub fn start_restore_trash(
    app: AppHandle,
    state: State<'_, TransferManagerState>,
    ids: Vec<String>,
) -> Result<u64, String> {
    let job_id = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    state.cancellations.lock().unwrap().insert(job_id, Arc::clone(&cancel));

    thread::spawn(move || {
        let matched: Vec<_> = trash::os_limited::list()
            .unwrap_or_default()
            .into_iter()
            .filter(|it| ids.contains(&it.id.to_string_lossy().to_string()))
            .collect();
        let total = matched.len() as u64;
        let mut done = 0u64;
        for item in matched {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let _ = trash::os_limited::restore_all([item]);
            done += 1;
            let _ = app.emit(
                "transfer-progress",
                TransferProgressEvent {
                    job_id,
                    operation: "restore".into(),
                    phase: format!("Restoring ({done}/{total})..."),
                    total_files: total,
                    files_done: done,
                    total_bytes: total,
                    bytes_done: done,
                    speed_mib_s: 0.0,
                    done: false,
                    error: None,
                },
            );
        }
        let _ = app.emit(
            "transfer-progress",
            TransferProgressEvent {
                job_id,
                operation: "restore".into(),
                phase: format!("Restored {done} item(s)"),
                total_files: total,
                files_done: done,
                total_bytes: total,
                bytes_done: done,
                speed_mib_s: 0.0,
                done: true,
                error: None,
            },
        );
    });

    Ok(job_id)
}
