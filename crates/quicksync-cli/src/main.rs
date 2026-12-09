mod cli;
mod progress;

use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use clap::Parser;
use quicksync_core::copier::run_transfer;
use quicksync_core::platform::default_thread_count;
use quicksync_core::progress::{format_bytes, format_speed};
use quicksync_core::sync::{run_bench, run_sync, run_verify, SyncOptions};
use serde::Serialize;

use crate::cli::{Cli, Commands};
use crate::progress::CliProgress;

#[derive(Debug, Serialize)]
struct SystemInfo {
    name: &'static str,
    version: &'static str,
    os: &'static str,
    arch: &'static str,
    logical_cores: usize,
    default_threads: usize,
    default_chunk_size_mib: usize,
    default_buffer_size_kib: usize,
    default_large_threshold_mib: usize,
    executable: String,
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    let cancel = Arc::new(AtomicBool::new(false));
    {
        let cancel_flag = Arc::clone(&cancel);
        let _ = ctrlc::set_handler(move || {
            cancel_flag.store(true, Ordering::SeqCst);
        });
    }

    match run(cli, Arc::clone(&cancel)) {
        Ok(code) => {
            if cancel.load(Ordering::SeqCst) {
                ExitCode::from(130)
            } else {
                code
            }
        }
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli, cancel: Arc<AtomicBool>) -> anyhow::Result<ExitCode> {
    match cli.command {
        Commands::Copy(args) => {
            if args.paths.len() < 2 {
                anyhow::bail!("Expected at least one SOURCE and a DEST path (e.g. `cpc copy <SRC> <DEST>`)");
            }
            let (dest, sources) = args.paths.split_last().unwrap();
            let cfg = args.common.to_engine_config(args.verify)?;
            let quiet = args.common.quiet || args.common.json;
            let ui = CliProgress::new(quiet, "Scanning sources for copy...");
            let summary = run_transfer(sources, dest, false, &cfg, ui.counters(), &ui, Arc::clone(&cancel))?;

            finish_transfer_ui(&ui, &summary, &cancel);
            if args.common.json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else if !summary.is_ok() {
                for e in &summary.errors {
                    eprintln!("  • {e}");
                }
            }
            Ok(if summary.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
        }

        Commands::Move(args) => {
            if args.paths.len() < 2 {
                anyhow::bail!("Expected at least one SOURCE and a DEST path (e.g. `cpc move <SRC> <DEST>`)");
            }
            let (dest, sources) = args.paths.split_last().unwrap();
            let verify = !args.no_verify;
            let cfg = args.common.to_engine_config(verify)?;
            let quiet = args.common.quiet || args.common.json;
            let ui = CliProgress::new(quiet, "Scanning sources for move...");
            let summary = run_transfer(sources, dest, true, &cfg, ui.counters(), &ui, Arc::clone(&cancel))?;

            finish_transfer_ui(&ui, &summary, &cancel);
            if args.common.json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else if !summary.is_ok() {
                for e in &summary.errors {
                    eprintln!("  • {e}");
                }
            }
            Ok(if summary.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
        }

        Commands::Sync(args) => {
            let cfg = args.common.to_engine_config(args.verify)?;
            let quiet = args.common.quiet || args.common.json;
            let ui = CliProgress::new(quiet, "Scanning & comparing directory trees...");
            let opts = SyncOptions {
                delete: args.delete,
                checksum: args.checksum,
            };
            let summary = run_sync(&args.source, &args.dest, &opts, &cfg, ui.counters(), &ui, Arc::clone(&cancel))?;

            if summary.is_ok() {
                ui.finish(&format!(
                    "Sync complete: {} updated, {} up-to-date, {} deleted in {:.2}s ({})",
                    summary.files_transferred,
                    summary.files_skipped,
                    summary.files_deleted,
                    summary.elapsed_secs,
                    format_speed(summary.bytes_transferred, summary.elapsed_secs)
                ));
            } else {
                ui.finish_with_error(&format!("Sync finished with {} error(s)", summary.errors.len()));
            }

            if args.common.json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else if !summary.is_ok() {
                for e in &summary.errors {
                    eprintln!("  • {e}");
                }
            }
            Ok(if summary.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
        }

        Commands::Verify(args) => {
            let threads = args.threads.unwrap_or_else(default_thread_count).max(1);
            let quiet = args.quiet || args.json;
            let ui = CliProgress::new(quiet, "Scanning files for verification...");
            let report = run_verify(&args.source, &args.dest, args.quick, threads, ui.counters(), &ui, cancel)?;

            if report.is_ok() {
                ui.finish(&format!(
                    "Verified {}/{} files ({}) in {:.2}s ({}) — all matched",
                    report.matched,
                    report.files_checked,
                    format_bytes(report.bytes_checked),
                    report.elapsed_secs,
                    format_speed(report.bytes_checked, report.elapsed_secs)
                ));
            } else {
                ui.finish_with_error(&format!(
                    "Verification failed: {} mismatched, {} missing, {} errors",
                    report.mismatched.len(),
                    report.missing.len(),
                    report.errors.len()
                ));
            }

            if args.json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else if !report.is_ok() {
                for m in &report.mismatched {
                    eprintln!("  [MISMATCH] {m}");
                }
                for m in &report.missing {
                    eprintln!("  [MISSING]  {m}");
                }
                for e in &report.errors {
                    eprintln!("  [ERROR]    {e}");
                }
            }
            Ok(if report.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
        }

        Commands::Bench(args) => {
            let threads = args.threads.unwrap_or_else(default_thread_count).max(1);
            let quiet = args.quiet || args.json;
            let ui = CliProgress::new(quiet, "Preparing temporary benchmark files...");
            let report = run_bench(
                &args.source_dir,
                &args.dest_dir,
                args.size_mb,
                args.small_files,
                threads,
                &ui,
                cancel,
            )?;

            ui.finish(&format!(
                "Benchmark complete: Large {:.1} MiB/s | Small {:.1} MiB/s ({:.0} files/s) @ {threads} threads",
                report.large_file_mib_per_sec,
                report.small_files_mib_per_sec,
                report.small_files_per_sec
            ));

            if args.json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            }
            Ok(ExitCode::SUCCESS)
        }

        Commands::Info(args) => {
            let exe = std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| "unknown".to_string());
            let logical_cores = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1);
            let info = SystemInfo {
                name: "Quick Sync (cpc)",
                version: env!("CARGO_PKG_VERSION"),
                os: std::env::consts::OS,
                arch: std::env::consts::ARCH,
                logical_cores,
                default_threads: default_thread_count(),
                default_chunk_size_mib: 4,
                default_buffer_size_kib: 1024,
                default_large_threshold_mib: 8,
                executable: exe,
            };
            if args.json {
                println!("{}", serde_json::to_string_pretty(&info)?);
            } else {
                println!("{} v{}", info.name, info.version);
                println!("  Platform         : {}/{}", info.os, info.arch);
                println!("  Logical cores    : {}", info.logical_cores);
                println!("  Default threads  : {}", info.default_threads);
                println!(
                    "  Chunk size       : {} MiB (large files >= {} MiB)",
                    info.default_chunk_size_mib, info.default_large_threshold_mib
                );
                println!("  Worker buffer    : {} KiB", info.default_buffer_size_kib);
                println!("  Executable       : {}", info.executable);
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn finish_transfer_ui(
    ui: &CliProgress,
    summary: &quicksync_core::copier::TransferSummary,
    cancel: &AtomicBool,
) {
    if summary.instant_rename {
        ui.finish(&format!(
            "Moved instantly (same-volume rename) in {:.2}s",
            summary.elapsed_secs
        ));
    } else if cancel.load(Ordering::Relaxed) {
        ui.finish_with_error(&format!(
            "Cancelled after {:.2}s ({} files, {})",
            summary.elapsed_secs,
            summary.files_transferred,
            format_bytes(summary.bytes_transferred)
        ));
    } else if !summary.is_ok() {
        ui.finish_with_error(&format!(
            "Completed with {} error(s) in {:.2}s ({} files, {}, {})",
            summary.errors.len(),
            summary.elapsed_secs,
            summary.files_transferred,
            format_bytes(summary.bytes_transferred),
            format_speed(summary.bytes_transferred, summary.elapsed_secs)
        ));
    } else {
        let prefix = if summary.dry_run {
            "Dry-run: would transfer"
        } else {
            "Done:"
        };
        ui.finish(&format!(
            "{prefix} {} files ({}) in {:.2}s ({}) | skipped: {}{}",
            summary.files_transferred,
            format_bytes(summary.bytes_transferred),
            summary.elapsed_secs,
            format_speed(summary.bytes_transferred, summary.elapsed_secs),
            summary.files_skipped,
            if summary.files_verified > 0 {
                format!(" | verified: {}", summary.files_verified)
            } else {
                String::new()
            }
        ));
    }
}
