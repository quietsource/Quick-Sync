use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Context, Result};
use jwalk::WalkDir;
use rayon::prelude::*;
use serde::Serialize;

use crate::cli::{BenchArgs, SyncArgs, VerifyArgs};
use crate::engine::config::EngineConfig;
use crate::engine::copier::{process_item, TransferSummary};
use crate::engine::verify::{verify_pair_blake3, verify_pair_quick, VerifyReport};
use crate::engine::walker::TransferItem;
use crate::platform::{default_thread_count, normalize_path};
use crate::ui::progress::{format_bytes, format_speed, ProgressUi};

/// One-way high-speed directory synchronization.
pub fn run_sync(args: &SyncArgs, cancel: Arc<AtomicBool>) -> Result<TransferSummary> {
    if !args.source.is_dir() {
        anyhow::bail!("Sync source '{}' must be an existing directory", args.source.display());
    }
    let cfg = EngineConfig::from_common(&args.common, args.verify)?;
    let mut ui = ProgressUi::new(cfg.quiet, "Scanning & comparing directory trees...");
    let counters = ui.counters();

    if !cfg.dry_run {
        fs::create_dir_all(normalize_path(&args.dest))?;
    }

    // 1. Collect source files
    let mut src_rel_set = HashSet::new();
    let mut to_copy = Vec::new();

    let walker = WalkDir::new(&args.source)
        .skip_hidden(false)
        .follow_links(false)
        .parallelism(jwalk::Parallelism::RayonNewPool(cfg.threads.min(8)));

    for entry in walker.into_iter().flatten() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let path = entry.path();
        let rel = match path.strip_prefix(&args.source) {
            Ok(r) if !r.as_os_str().is_empty() => r.to_path_buf(),
            _ => continue,
        };

        if entry.file_type().is_dir() {
            if let Some(ref ex) = cfg.exclude {
                if ex.is_match(&rel) {
                    continue;
                }
            }
            src_rel_set.insert(rel.clone());
            if !cfg.dry_run {
                let _ = fs::create_dir_all(normalize_path(&args.dest.join(&rel)));
            }
        } else if entry.file_type().is_file() {
            if !cfg.matches_filters(&rel) {
                continue;
            }
            src_rel_set.insert(rel.clone());
            let dst_file = args.dest.join(&rel);
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);

            let needs_copy = if !normalize_path(&dst_file).exists() {
                true
            } else if args.checksum {
                !verify_pair_blake3(&path, &dst_file, Some(&cancel)).unwrap_or(false)
            } else {
                !verify_pair_quick(&path, &dst_file).unwrap_or(false)
            };

            counters.total_files.fetch_add(1, Ordering::Relaxed);
            counters.total_bytes.fetch_add(size, Ordering::Relaxed);

            if needs_copy {
                if let Some(parent) = dst_file.parent() {
                    if !cfg.dry_run {
                        let _ = fs::create_dir_all(normalize_path(parent));
                    }
                }
                to_copy.push(TransferItem {
                    src: path,
                    dst: dst_file,
                    size,
                });
            } else {
                counters.files_skipped.fetch_add(1, Ordering::Relaxed);
                counters.bytes_done.fetch_add(size, Ordering::Relaxed);
            }
        }
    }

    // 2. Copy changed/new files concurrently
    ui.start_transfer_bar(if cfg.dry_run { "Dry-run sync" } else { "Syncing" });
    ui.set_phase(format!(
        "Syncing {} changed file(s) with {} workers...",
        to_copy.len(),
        cfg.threads
    ));

    let errors: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(cfg.threads)
        .build()?;

    pool.install(|| {
        to_copy.par_iter().for_each(|item| {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let mut buf = vec![0u8; cfg.buffer_size];
            if let Err(err) = process_item(item, false, &cfg, &counters, &cancel, &mut buf) {
                counters.errors.fetch_add(1, Ordering::Relaxed);
                errors
                    .lock()
                    .unwrap()
                    .push(format!("{} -> {}: {err:#}", item.src.display(), item.dst.display()));
            }
        });
    });

    // 3. Optional mirror delete of extraneous destination files
    let mut deleted = 0u64;
    if args.delete && !cancel.load(Ordering::Relaxed) && args.dest.exists() {
        ui.set_phase("Removing extraneous destination files (--delete)...");
        let mut extra_files = Vec::new();
        let mut extra_dirs = Vec::new();

        for entry in WalkDir::new(&args.dest).skip_hidden(false).into_iter().flatten() {
            let path = entry.path();
            let rel = match path.strip_prefix(&args.dest) {
                Ok(r) if !r.as_os_str().is_empty() => r.to_path_buf(),
                _ => continue,
            };
            if !src_rel_set.contains(&rel) {
                if entry.file_type().is_dir() {
                    extra_dirs.push(path);
                } else {
                    extra_files.push(path);
                }
            }
        }

        for f in extra_files {
            if !cfg.dry_run {
                if fs::remove_file(normalize_path(&f)).is_ok() {
                    deleted += 1;
                }
            } else {
                deleted += 1;
            }
        }
        // Remove deepest directories first
        extra_dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
        for d in extra_dirs {
            if !cfg.dry_run {
                let _ = fs::remove_dir(normalize_path(&d));
            }
        }
    }

    let elapsed = ui.elapsed().as_secs_f64();
    let files_done = counters.files_done.load(Ordering::Relaxed);
    let files_skipped = counters.files_skipped.load(Ordering::Relaxed);
    let files_verified = counters.files_verified.load(Ordering::Relaxed);
    let bytes_done = counters.bytes_done.load(Ordering::Relaxed);
    let errs = errors.lock().unwrap().clone();
    let avg_mib_s = if elapsed > 0.0001 {
        (bytes_done as f64 / (1024.0 * 1024.0)) / elapsed
    } else {
        0.0
    };

    if errs.is_empty() {
        ui.finish(&format!(
            "Sync complete: {files_done} updated, {files_skipped} up-to-date, {deleted} deleted in {:.2}s ({})",
            elapsed,
            format_speed(bytes_done, elapsed)
        ));
    } else {
        ui.finish_with_error(&format!("Sync finished with {} error(s)", errs.len()));
    }

    Ok(TransferSummary {
        operation: "sync".to_string(),
        dry_run: cfg.dry_run,
        files_transferred: files_done,
        files_skipped,
        files_verified,
        files_deleted: deleted,
        bytes_transferred: bytes_done,
        errors: errs,
        elapsed_secs: elapsed,
        avg_mib_per_sec: avg_mib_s,
    })
}

/// Parallel integrity verification between `args.source` and `args.dest`.
pub fn run_verify(args: &VerifyArgs, cancel: Arc<AtomicBool>) -> Result<VerifyReport> {
    let threads = args.threads.unwrap_or_else(default_thread_count).max(1);
    let quiet = args.quiet || args.json;
    let mut ui = ProgressUi::new(
        quiet,
        if args.quick {
            "Scanning files for quick verification..."
        } else {
            "Scanning files for BLAKE3 verification..."
        },
    );
    let counters = ui.counters();

    let mut pairs: Vec<(PathBuf, PathBuf, u64)> = Vec::new();
    if args.source.is_file() {
        let size = fs::metadata(normalize_path(&args.source))?.len();
        counters.total_files.fetch_add(1, Ordering::Relaxed);
        counters.total_bytes.fetch_add(size, Ordering::Relaxed);
        let dst = if args.dest.is_dir() {
            args.dest.join(args.source.file_name().context("Invalid source name")?)
        } else {
            args.dest.clone()
        };
        pairs.push((args.source.clone(), dst, size));
    } else if args.source.is_dir() {
        for entry in WalkDir::new(&args.source).skip_hidden(false).into_iter().flatten() {
            if entry.file_type().is_file() {
                let path = entry.path();
                if let Ok(rel) = path.strip_prefix(&args.source) {
                    let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    counters.total_files.fetch_add(1, Ordering::Relaxed);
                    counters.total_bytes.fetch_add(size, Ordering::Relaxed);
                    let dst = args.dest.join(rel);
                    pairs.push((path, dst, size));
                }
            }
        }
    } else {
        anyhow::bail!("Source '{}' does not exist", args.source.display());
    }

    ui.start_transfer_bar("Verifying");
    ui.set_phase(format!(
        "Verifying {} file(s) with {} workers ({})...",
        pairs.len(),
        threads,
        if args.quick { "size+mtime" } else { "BLAKE3" }
    ));

    let mismatched = Arc::new(Mutex::new(Vec::new()));
    let missing = Arc::new(Mutex::new(Vec::new()));
    let errors = Arc::new(Mutex::new(Vec::new()));

    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build()?;
    pool.install(|| {
        pairs.par_iter().for_each(|(src, dst, size)| {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            if !normalize_path(dst).exists() {
                missing.lock().unwrap().push(dst.display().to_string());
                counters.files_done.fetch_add(1, Ordering::Relaxed);
                counters.bytes_done.fetch_add(*size, Ordering::Relaxed);
                return;
            }
            let res = if args.quick {
                verify_pair_quick(src, dst).map_err(anyhow::Error::from)
            } else {
                verify_pair_blake3(src, dst, Some(&cancel))
            };
            match res {
                Ok(true) => {
                    counters.files_verified.fetch_add(1, Ordering::Relaxed);
                }
                Ok(false) => {
                    mismatched.lock().unwrap().push(dst.display().to_string());
                }
                Err(e) => {
                    errors.lock().unwrap().push(format!("{}: {e}", dst.display()));
                }
            }
            counters.files_done.fetch_add(1, Ordering::Relaxed);
            counters.bytes_done.fetch_add(*size, Ordering::Relaxed);
        });
    });

    let elapsed = ui.elapsed().as_secs_f64();
    let matched = counters.files_verified.load(Ordering::Relaxed);
    let files_checked = counters.files_done.load(Ordering::Relaxed);
    let bytes_checked = counters.bytes_done.load(Ordering::Relaxed);
    let mis = mismatched.lock().unwrap().clone();
    let miss = missing.lock().unwrap().clone();
    let errs = errors.lock().unwrap().clone();

    let report = VerifyReport {
        files_checked,
        bytes_checked,
        matched,
        mismatched: mis,
        missing: miss,
        errors: errs,
        elapsed_secs: elapsed,
    };

    if report.is_ok() {
        ui.finish(&format!(
            "Verified {matched}/{files_checked} files ({}) in {:.2}s ({}) — all matched",
            format_bytes(bytes_checked),
            elapsed,
            format_speed(bytes_checked, elapsed)
        ));
    } else {
        ui.finish_with_error(&format!(
            "Verification failed: {} mismatched, {} missing, {} errors",
            report.mismatched.len(),
            report.missing.len(),
            report.errors.len()
        ));
    }

    Ok(report)
}

#[derive(Debug, Clone, Serialize)]
pub struct BenchReport {
    pub threads: usize,
    pub large_file_mib: usize,
    pub large_file_mib_per_sec: f64,
    pub small_files_count: usize,
    pub small_files_mib_per_sec: f64,
    pub small_files_per_sec: f64,
    pub recommended_threads: usize,
}

/// Runs a controlled large-file + small-file concurrent benchmark between two directories.
pub fn run_bench(args: &BenchArgs, cancel: Arc<AtomicBool>) -> Result<BenchReport> {
    let threads = args.threads.unwrap_or_else(default_thread_count).max(1);
    let quiet = args.quiet || args.json;
    let mut ui = ProgressUi::new(quiet, "Preparing temporary benchmark files...");

    let pid = std::process::id();
    let src_bench = args.source_dir.join(format!(".cpc_bench_src_{pid}"));
    let dst_bench = args.dest_dir.join(format!(".cpc_bench_dst_{pid}"));
    fs::create_dir_all(normalize_path(&src_bench))?;
    fs::create_dir_all(normalize_path(&dst_bench))?;

    let result = (|| -> Result<BenchReport> {
        // 1. Create large file
        let large_src = src_bench.join("large_bench.bin");
        let block = vec![0xA5u8; 1024 * 1024];
        {
            let mut f = File::create(normalize_path(&large_src))?;
            for _ in 0..args.size_mb {
                f.write_all(&block)?;
            }
            f.flush()?;
        }

        // 2. Benchmark large file copy
        ui.set_phase(format!(
            "Benchmarking large-file parallel I/O ({} MiB, {threads} threads)...",
            args.size_mb
        ));
        let cfg = EngineConfig {
            threads,
            chunk_size: 4 * 1024 * 1024,
            buffer_size: 1024 * 1024,
            large_file_threshold: 8 * 1024 * 1024,
            conflict: crate::cli::ConflictPolicy::Overwrite,
            verify: false,
            preserve_timestamps: false,
            retries: 1,
            dry_run: false,
            quiet: true,
            json: false,
            include: None,
            exclude: None,
        };
        let t0 = Instant::now();
        let large_dst = dst_bench.join("large_bench.bin");
        let item = TransferItem {
            src: large_src,
            dst: large_dst,
            size: (args.size_mb as u64) * 1024 * 1024,
        };
        let dummy_counters = crate::ui::progress::TransferCounters::default();
        let mut buf = vec![0u8; cfg.buffer_size];
        process_item(&item, false, &cfg, &dummy_counters, &cancel, &mut buf)?;
        let large_secs = t0.elapsed().as_secs_f64().max(0.0001);
        let large_mib_s = (args.size_mb as f64) / large_secs;

        // 3. Create & benchmark small files (64 KiB each)
        ui.set_phase(format!(
            "Benchmarking {} small files (64 KiB each, {threads} threads)...",
            args.small_files
        ));
        let small_src_dir = src_bench.join("small");
        let small_dst_dir = dst_bench.join("small");
        fs::create_dir_all(normalize_path(&small_src_dir))?;
        fs::create_dir_all(normalize_path(&small_dst_dir))?;
        let small_data = vec![0x5Au8; 64 * 1024];
        let small_items: Vec<TransferItem> = (0..args.small_files)
            .map(|i| {
                let s = small_src_dir.join(format!("f_{i:05}.bin"));
                let _ = fs::write(normalize_path(&s), &small_data);
                TransferItem {
                    src: s,
                    dst: small_dst_dir.join(format!("f_{i:05}.bin")),
                    size: 64 * 1024,
                }
            })
            .collect();

        let t1 = Instant::now();
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build()?;
        pool.install(|| {
            small_items.par_iter().for_each(|it| {
                let mut b = vec![0u8; 64 * 1024];
                let _ = process_item(it, false, &cfg, &dummy_counters, &cancel, &mut b);
            });
        });
        let small_secs = t1.elapsed().as_secs_f64().max(0.0001);
        let total_small_mib = (args.small_files as f64 * 64.0) / 1024.0;
        let small_mib_s = total_small_mib / small_secs;
        let small_fps = (args.small_files as f64) / small_secs;

        ui.finish(&format!(
            "Benchmark complete: Large {:.1} MiB/s | Small {:.1} MiB/s ({:.0} files/s) @ {threads} threads",
            large_mib_s, small_mib_s, small_fps
        ));

        Ok(BenchReport {
            threads,
            large_file_mib: args.size_mb,
            large_file_mib_per_sec: large_mib_s,
            small_files_count: args.small_files,
            small_files_mib_per_sec: small_mib_s,
            small_files_per_sec: small_fps,
            recommended_threads: threads,
        })
    })();

    // Always clean up temporary benchmark directories
    let _ = fs::remove_dir_all(normalize_path(&src_bench));
    let _ = fs::remove_dir_all(normalize_path(&dst_bench));
    result
}
