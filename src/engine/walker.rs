use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result};
use jwalk::WalkDir;

use crate::engine::config::EngineConfig;
use crate::platform::normalize_path;
use crate::ui::progress::TransferCounters;

#[derive(Debug, Clone)]
pub struct TransferItem {
    pub src: PathBuf,
    pub dst: PathBuf,
    pub size: u64,
}

/// Collects all files to be transferred from `sources` to `dest` via parallel pre-scan.
/// Creates destination directories ahead of time (unless `config.dry_run`).
pub fn collect_transfer_items(
    sources: &[PathBuf],
    dest: &Path,
    config: &EngineConfig,
    counters: &TransferCounters,
    cancel: &AtomicBool,
) -> Result<Vec<TransferItem>> {
    let dest_exists_as_dir = dest.is_dir();
    let multi_source = sources.len() > 1;

    if multi_source && dest.exists() && !dest_exists_as_dir {
        anyhow::bail!(
            "Destination '{}' must be a directory when transferring multiple sources",
            dest.display()
        );
    }

    let mut items = Vec::new();

    for src in sources {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if !src.exists() {
            anyhow::bail!("Source path does not exist: '{}'", src.display());
        }

        if src.is_file() {
            let file_name = src
                .file_name()
                .with_context(|| format!("Invalid source file name: '{}'", src.display()))?;
            let target_file = if dest_exists_as_dir || multi_source {
                dest.join(file_name)
            } else {
                dest.to_path_buf()
            };

            if !config.matches_filters(Path::new(file_name)) {
                continue;
            }

            if let Some(parent) = target_file.parent() {
                if !config.dry_run && !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(normalize_path(parent))?;
                }
            }

            let size = std::fs::metadata(normalize_path(src))?.len();
            counters.total_files.fetch_add(1, Ordering::Relaxed);
            counters.total_bytes.fetch_add(size, Ordering::Relaxed);
            items.push(TransferItem {
                src: src.clone(),
                dst: target_file,
                size,
            });
        } else if src.is_dir() {
            let root_dst = if multi_source {
                let dir_name = src
                    .file_name()
                    .with_context(|| format!("Invalid source dir name: '{}'", src.display()))?;
                dest.join(dir_name)
            } else if dest_exists_as_dir && !same_dir_name(src, dest) {
                let dir_name = src
                    .file_name()
                    .with_context(|| format!("Invalid source dir name: '{}'", src.display()))?;
                dest.join(dir_name)
            } else {
                dest.to_path_buf()
            };

            if !config.dry_run {
                std::fs::create_dir_all(normalize_path(&root_dst))?;
            }

            walk_directory_into_vec(src, &root_dst, config, &mut items, counters, cancel)?;
        }
    }

    Ok(items)
}

/// Returns true if `src` and `dst` have the same final directory name
/// (case-insensitive on Windows, exact on Unix) to prevent `Dst/Dst` double-nesting.
pub fn same_dir_name(src: &Path, dst: &Path) -> bool {
    match (src.file_name(), dst.file_name()) {
        (Some(a), Some(b)) => {
            #[cfg(windows)]
            {
                a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
            }
            #[cfg(not(windows))]
            {
                a == b
            }
        }
        _ => false,
    }
}

/// Walks a single source directory in parallel using `jwalk` and collects files into `out`.
pub fn walk_directory_into_vec(
    src_root: &Path,
    dst_root: &Path,
    config: &EngineConfig,
    out: &mut Vec<TransferItem>,
    counters: &TransferCounters,
    cancel: &AtomicBool,
) -> Result<()> {
    let walker = WalkDir::new(src_root)
        .skip_hidden(false)
        .follow_links(false)
        .parallelism(jwalk::Parallelism::RayonNewPool(config.threads.min(8)));

    for entry in walker {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let entry = match entry {
            Ok(e) => e,
            Err(err) => {
                counters.errors.fetch_add(1, Ordering::Relaxed);
                eprintln!("Warning: failed to read entry during scan: {err}");
                continue;
            }
        };

        let path = entry.path();
        let rel = match path.strip_prefix(src_root) {
            Ok(r) if !r.as_os_str().is_empty() => r,
            _ => continue,
        };

        if entry.file_type().is_dir() {
            if let Some(ref ex) = config.exclude {
                if ex.is_match(rel) {
                    continue;
                }
            }
            if !config.dry_run {
                let target_dir = dst_root.join(rel);
                let _ = std::fs::create_dir_all(normalize_path(&target_dir));
            }
        } else if entry.file_type().is_file() {
            if !config.matches_filters(rel) {
                continue;
            }
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            let target_file = dst_root.join(rel);
            if let Some(parent) = target_file.parent() {
                if !config.dry_run {
                    let _ = std::fs::create_dir_all(normalize_path(parent));
                }
            }

            counters.total_files.fetch_add(1, Ordering::Relaxed);
            counters.total_bytes.fetch_add(size, Ordering::Relaxed);

            out.push(TransferItem {
                src: path,
                dst: target_file,
                size,
            });
        }
    }

    Ok(())
}
