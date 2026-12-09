use anyhow::{Context, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};

use crate::cli::{ConflictPolicy, TransferCommonArgs};
use crate::platform::default_thread_count;

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub threads: usize,
    pub chunk_size: usize,
    pub buffer_size: usize,
    pub large_file_threshold: u64,
    pub conflict: ConflictPolicy,
    pub verify: bool,
    pub preserve_timestamps: bool,
    pub retries: u32,
    pub dry_run: bool,
    pub quiet: bool,
    pub json: bool,
    pub include: Option<GlobSet>,
    pub exclude: Option<GlobSet>,
}

impl EngineConfig {
    pub fn from_common(common: &TransferCommonArgs, verify: bool) -> Result<Self> {
        let threads = common.threads.unwrap_or_else(default_thread_count).max(1);
        let chunk_size = common.chunk_size_mib.max(1) * 1024 * 1024;
        let buffer_size = common.buffer_size_kib.max(16) * 1024;
        let large_file_threshold = (common.large_threshold_mib.max(1) as u64) * 1024 * 1024;

        let include = build_globset(&common.include)?;
        let exclude = build_globset(&common.exclude)?;

        Ok(Self {
            threads,
            chunk_size,
            buffer_size,
            large_file_threshold,
            conflict: common.resolved_conflict_policy(),
            verify,
            preserve_timestamps: common.preserve_timestamps,
            retries: common.retries,
            dry_run: common.dry_run,
            quiet: common.quiet || common.json,
            json: common.json,
            include,
            exclude,
        })
    }

    pub fn matches_filters(&self, rel_path: &std::path::Path) -> bool {
        if let Some(ref ex) = self.exclude {
            if ex.is_match(rel_path) {
                return false;
            }
        }
        if let Some(ref inc) = self.include {
            return inc.is_match(rel_path);
        }
        true
    }
}

fn build_globset(patterns: &[String]) -> Result<Option<GlobSet>> {
    if patterns.is_empty() {
        return Ok(None);
    }
    let mut builder = GlobSetBuilder::new();
    for raw in patterns {
        let anchored = raw.starts_with('/') || raw.starts_with('\\');
        let cleaned = raw
            .replace('\\', "/")
            .trim_start_matches('/')
            .trim_end_matches('/')
            .to_string();
        if cleaned.is_empty() {
            continue;
        }

        // Always add the normalized pattern itself
        builder.add(
            Glob::new(&cleaned).with_context(|| format!("Invalid glob pattern: '{raw}'"))?,
        );

        // If it doesn't already end with `/**`, also match everything inside it as a directory
        if !cleaned.ends_with("/**") {
            let dir_glob = format!("{cleaned}/**");
            builder.add(Glob::new(&dir_glob)?);
        }

        // If not root-anchored (no leading `/`) and not already starting with `**/`,
        // also match nested occurrences (e.g. `--exclude node_modules` or `--exclude *.tmp`)
        if !anchored && !cleaned.starts_with("**/") {
            builder.add(Glob::new(&format!("**/{cleaned}"))?);
            if !cleaned.ends_with("/**") {
                builder.add(Glob::new(&format!("**/{cleaned}/**"))?);
            }
        }
    }
    Ok(Some(builder.build()?))
}
