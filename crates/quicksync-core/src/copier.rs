use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use rayon::prelude::*;
use serde::Serialize;

use crate::config::{ConflictPolicy, EngineConfig};
use crate::platform::{
    normalize_path, open_read_sequential, open_write_create, read_at_offset, same_volume,
    write_all_at_offset,
};
use crate::progress::{format_bytes, ProgressObserver, TransferCounters};
use crate::verify::verify_pair_blake3;
use crate::walker::{collect_transfer_items, same_dir_name, TransferItem};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize)]
pub struct TransferSummary {
    pub operation: String,
    pub dry_run: bool,
    pub files_transferred: u64,
    pub files_skipped: u64,
    pub files_verified: u64,
    pub files_deleted: u64,
    pub bytes_transferred: u64,
    pub errors: Vec<String>,
    pub elapsed_secs: f64,
    pub avg_mib_per_sec: f64,
    pub instant_rename: bool,
}

impl TransferSummary {
    pub fn is_ok(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Runs a concurrent `copy` or `move` operation from `sources` to `dest`.
pub fn run_transfer(
    sources: &[PathBuf],
    dest: &Path,
    is_move: bool,
    config: &EngineConfig,
    counters: Arc<TransferCounters>,
    observer: &dyn ProgressObserver,
    cancel: Arc<AtomicBool>,
) -> Result<TransferSummary> {
    let op_name = if is_move { "move" } else { "copy" };
    let started = Instant::now();
    observer.on_phase(&format!("Scanning sources for {op_name}..."));

    // Fast path for same-volume move when not dry-run and no include/exclude filters
    if is_move
        && !config.dry_run
        && config.include.is_none()
        && config.exclude.is_none()
        && sources.len() == 1
        && same_volume(&sources[0], dest)
        && config.conflict == ConflictPolicy::Overwrite
    {
        let src = &sources[0];
        let target = if dest.is_dir() && !(src.is_dir() && same_dir_name(src, dest)) {
            dest.join(src.file_name().context("Invalid source name")?)
        } else {
            dest.to_path_buf()
        };
        if let Some(parent) = target.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(normalize_path(parent));
            }
        }
        if fs::rename(normalize_path(src), normalize_path(&target)).is_ok() {
            let elapsed = started.elapsed().as_secs_f64();
            return Ok(TransferSummary {
                operation: op_name.to_string(),
                dry_run: false,
                files_transferred: 1,
                files_skipped: 0,
                files_verified: 0,
                files_deleted: 0,
                bytes_transferred: 0,
                errors: vec![],
                elapsed_secs: elapsed,
                avg_mib_per_sec: 0.0,
                instant_rename: true,
            });
        }
    }

    // 1. Parallel pre-scan pass so total_files & total_bytes are locked in before transfer bar starts
    let items = collect_transfer_items(sources, dest, config, &counters, &cancel)?;

    observer.on_start_transfer(if config.dry_run {
        "Dry-run"
    } else if is_move {
        "Moving"
    } else {
        "Copying"
    });

    observer.on_phase(&if config.dry_run {
        format!(
            "Dry-run: {} files ({}) with {} workers...",
            items.len(),
            format_bytes(counters.total_bytes.load(Ordering::Relaxed)),
            config.threads
        )
    } else if is_move {
        format!(
            "Moving with {} workers{}...",
            config.threads,
            if config.verify { " (BLAKE3 verified)" } else { "" }
        )
    } else {
        format!(
            "Copying with {} workers{}...",
            config.threads,
            if config.verify { " (BLAKE3 verified)" } else { "" }
        )
    });

    // 2. Process all discovered items concurrently across the worker pool
    let errors: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(config.threads)
        .build()?;

    pool.install(|| {
        items.par_iter().for_each(|item| {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let mut reusable_buf = vec![0u8; config.buffer_size];
            if let Err(err) = process_item(
                item,
                is_move,
                config,
                &counters,
                &cancel,
                &mut reusable_buf,
            ) {
                counters.errors.fetch_add(1, Ordering::Relaxed);
                errors
                    .lock()
                    .unwrap()
                    .push(format!("{} -> {}: {err:#}", item.src.display(), item.dst.display()));
            }
        });
    });

    // For move: clean up empty source directories only if no errors and not cancelled
    let errs = errors.lock().unwrap().clone();
    if is_move && !config.dry_run && errs.is_empty() && !cancel.load(Ordering::Relaxed) {
        observer.on_phase("Cleaning up empty source directories...");
        for src in sources {
            if src.is_dir() {
                remove_empty_dirs_recursive(src);
            }
        }
    }

    let elapsed = started.elapsed().as_secs_f64();
    let files_done = counters.files_done.load(Ordering::Relaxed);
    let files_skipped = counters.files_skipped.load(Ordering::Relaxed);
    let files_verified = counters.files_verified.load(Ordering::Relaxed);
    let bytes_done = counters.bytes_done.load(Ordering::Relaxed);
    let avg_mib_s = if elapsed > 0.0001 {
        (bytes_done as f64 / (1024.0 * 1024.0)) / elapsed
    } else {
        0.0
    };

    Ok(TransferSummary {
        operation: op_name.to_string(),
        dry_run: config.dry_run,
        files_transferred: files_done,
        files_skipped,
        files_verified,
        files_deleted: 0,
        bytes_transferred: bytes_done,
        errors: errs,
        elapsed_secs: elapsed,
        avg_mib_per_sec: avg_mib_s,
        instant_rename: false,
    })
}

pub fn process_item(
    item: &TransferItem,
    is_move: bool,
    cfg: &EngineConfig,
    counters: &TransferCounters,
    cancel: &AtomicBool,
    buf: &mut [u8],
) -> Result<()> {
    if should_skip(&item.src, &item.dst, cfg.conflict)? {
        counters.files_skipped.fetch_add(1, Ordering::Relaxed);
        counters.bytes_done.fetch_add(item.size, Ordering::Relaxed);
        return Ok(());
    }

    if cfg.dry_run {
        counters.files_done.fetch_add(1, Ordering::Relaxed);
        counters.bytes_done.fetch_add(item.size, Ordering::Relaxed);
        return Ok(());
    }

    let mut attempt = 0;
    loop {
        match copy_file_atomic(item, cfg, counters, cancel, buf) {
            Ok(()) => break,
            Err(err) => {
                if cancel.load(Ordering::Relaxed) || attempt >= cfg.retries {
                    return Err(err);
                }
                attempt += 1;
                thread::sleep(Duration::from_millis(100 * (1u64 << attempt.min(5))));
            }
        }
    }

    if cfg.verify {
        let ok = verify_pair_blake3(&item.src, &item.dst, Some(cancel))
            .context("BLAKE3 verification failed")?;
        if !ok {
            let _ = fs::remove_file(normalize_path(&item.dst));
            anyhow::bail!("BLAKE3 checksum mismatch after copy; removed corrupted destination");
        }
        counters.files_verified.fetch_add(1, Ordering::Relaxed);
    }

    if is_move && !cancel.load(Ordering::Relaxed) {
        fs::remove_file(normalize_path(&item.src))
            .with_context(|| format!("Failed to remove source '{}'", item.src.display()))?;
    }

    counters.files_done.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

fn should_skip(src: &Path, dst: &Path, policy: ConflictPolicy) -> Result<bool> {
    let dst_norm = normalize_path(dst);
    if !dst_norm.exists() {
        return Ok(false);
    }
    match policy {
        ConflictPolicy::Overwrite => Ok(false),
        ConflictPolicy::Skip => Ok(true),
        ConflictPolicy::Update => {
            let sm = fs::metadata(normalize_path(src))?;
            let dm = fs::metadata(&dst_norm)?;
            if sm.len() != dm.len() {
                return Ok(false);
            }
            match (sm.modified(), dm.modified()) {
                (Ok(st), Ok(dt)) => Ok(st <= dt),
                _ => Ok(false),
            }
        }
    }
}

fn copy_file_atomic(
    item: &TransferItem,
    cfg: &EngineConfig,
    counters: &TransferCounters,
    cancel: &AtomicBool,
    buf: &mut [u8],
) -> Result<()> {
    let tmp_path = make_temp_path(&item.dst);
    let result = if item.size >= cfg.large_file_threshold && cfg.threads > 1 {
        copy_large_file_chunked(&item.src, &tmp_path, item.size, cfg, counters, cancel)
    } else {
        copy_small_file_buffered(&item.src, &tmp_path, item.size, counters, cancel, buf)
    };

    if let Err(err) = result {
        let _ = fs::remove_file(normalize_path(&tmp_path));
        return Err(err);
    }

    if cfg.preserve_timestamps {
        if let Ok(meta) = fs::metadata(normalize_path(&item.src)) {
            let mut times = fs::FileTimes::new();
            if let Ok(mtime) = meta.modified() {
                times = times.set_modified(mtime);
            }
            if let Ok(atime) = meta.accessed() {
                times = times.set_accessed(atime);
            }
            if let Ok(f) = fs::OpenOptions::new().write(true).open(normalize_path(&tmp_path)) {
                let _ = f.set_times(times);
            }
        }
    }

    let tmp_norm = normalize_path(&tmp_path);
    let dst_norm = normalize_path(&item.dst);
    if let Err(e) = fs::rename(&tmp_norm, &dst_norm) {
        #[cfg(windows)]
        {
            if dst_norm.exists() {
                let _ = fs::remove_file(&dst_norm);
                fs::rename(&tmp_norm, &dst_norm)
                    .with_context(|| format!("Failed to commit '{}'", item.dst.display()))?;
            } else {
                let _ = fs::remove_file(&tmp_norm);
                return Err(e.into());
            }
        }
        #[cfg(not(windows))]
        {
            let _ = fs::remove_file(&tmp_norm);
            return Err(e.into());
        }
    }

    Ok(())
}

fn copy_small_file_buffered(
    src: &Path,
    tmp_dst: &Path,
    size: u64,
    counters: &TransferCounters,
    cancel: &AtomicBool,
    buf: &mut [u8],
) -> Result<()> {
    let mut reader = open_read_sequential(src)?;
    let mut writer = open_write_create(tmp_dst)?;
    if size > 0 {
        let _ = writer.set_len(size);
    }

    loop {
        if cancel.load(Ordering::Relaxed) {
            anyhow::bail!("Operation cancelled");
        }
        let n = reader.read(buf)?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n])?;
        counters.bytes_done.fetch_add(n as u64, Ordering::Relaxed);
    }
    writer.flush()?;
    Ok(())
}

fn copy_large_file_chunked(
    src: &Path,
    tmp_dst: &Path,
    size: u64,
    cfg: &EngineConfig,
    counters: &TransferCounters,
    cancel: &AtomicBool,
) -> Result<()> {
    let src_file = Arc::new(open_read_sequential(src)?);
    let dst_file = Arc::new(open_write_create(tmp_dst)?);
    dst_file.set_len(size)?;

    let chunk_size = cfg.chunk_size as u64;
    let num_chunks = size.div_ceil(chunk_size);
    let sub_buf_size = cfg.buffer_size.min(cfg.chunk_size);

    (0..num_chunks).into_par_iter().try_for_each(|idx| -> Result<()> {
        if cancel.load(Ordering::Relaxed) {
            anyhow::bail!("Operation cancelled");
        }
        let start = idx * chunk_size;
        let len = (size - start).min(chunk_size) as usize;
        let mut local_buf = vec![0u8; len.min(sub_buf_size)];
        let mut offset = start;
        let mut remaining = len;

        while remaining > 0 {
            if cancel.load(Ordering::Relaxed) {
                anyhow::bail!("Operation cancelled");
            }
            let to_read = remaining.min(local_buf.len());
            let n = read_at_offset(&src_file, &mut local_buf[..to_read], offset)?;
            if n == 0 {
                break;
            }
            write_all_at_offset(&dst_file, &local_buf[..n], offset)?;
            counters.bytes_done.fetch_add(n as u64, Ordering::Relaxed);
            offset += n as u64;
            remaining -= n;
        }
        Ok(())
    })?;

    dst_file.sync_data()?;
    Ok(())
}

fn make_temp_path(dst: &Path) -> PathBuf {
    let id = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let file_name = dst
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    dst.with_file_name(format!(".{file_name}.cpc.tmp.{pid}.{id}"))
}

fn remove_empty_dirs_recursive(dir: &Path) {
    if let Ok(entries) = fs::read_dir(normalize_path(dir)) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                remove_empty_dirs_recursive(&p);
            }
        }
    }
    let _ = fs::remove_dir(normalize_path(dir));
}
