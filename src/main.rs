mod cli;
mod engine;
mod platform;
mod ui;

use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use clap::Parser;
use serde::Serialize;

use crate::cli::{Cli, Commands};
use crate::engine::config::EngineConfig;
use crate::engine::copier::run_transfer;
use crate::engine::sync::{run_bench, run_sync, run_verify};
use crate::platform::default_thread_count;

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
            let cfg = EngineConfig::from_common(&args.common, args.verify)?;
            let summary = run_transfer(sources, dest, false, &cfg, cancel)?;
            if cfg.json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else if !summary.is_ok() {
                for e in &summary.errors {
                    eprintln!("  • {e}");
                }
            }
            Ok(if summary.is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }

        Commands::Move(args) => {
            if args.paths.len() < 2 {
                anyhow::bail!("Expected at least one SOURCE and a DEST path (e.g. `cpc move <SRC> <DEST>`)");
            }
            let (dest, sources) = args.paths.split_last().unwrap();
            // Cross-drive move verifies with BLAKE3 by default unless --no-verify is passed
            let verify = !args.no_verify;
            let cfg = EngineConfig::from_common(&args.common, verify)?;
            let summary = run_transfer(sources, dest, true, &cfg, cancel)?;
            if cfg.json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else if !summary.is_ok() {
                for e in &summary.errors {
                    eprintln!("  • {e}");
                }
            }
            Ok(if summary.is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }

        Commands::Sync(args) => {
            let summary = run_sync(&args, cancel)?;
            if args.common.json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else if !summary.is_ok() {
                for e in &summary.errors {
                    eprintln!("  • {e}");
                }
            }
            Ok(if summary.is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }

        Commands::Verify(args) => {
            let report = run_verify(&args, cancel)?;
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
            Ok(if report.is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }

        Commands::Bench(args) => {
            let report = run_bench(&args, cancel)?;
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
                name: "Copy Sync (cpc)",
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
                println!("  Chunk size       : {} MiB (large files >= {} MiB)", info.default_chunk_size_mib, info.default_large_threshold_mib);
                println!("  Worker buffer    : {} KiB", info.default_buffer_size_kib);
                println!("  Executable       : {}", info.executable);
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}
