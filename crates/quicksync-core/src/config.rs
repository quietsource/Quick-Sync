use std::path::Path;

use anyhow::{Context, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use serde::{Deserialize, Serialize};

use crate::platform::default_thread_count;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConflictPolicy {
    Overwrite,
    Skip,
    Update,
}

impl Default for ConflictPolicy {
    fn default() -> Self {
        Self::Overwrite
    }
}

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
    pub include: Option<GlobSet>,
    pub exclude: Option<GlobSet>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            threads: default_thread_count(),
            chunk_size: 4 * 1024 * 1024,
            buffer_size: 1024 * 1024,
            large_file_threshold: 8 * 1024 * 1024,
            conflict: ConflictPolicy::Overwrite,
            verify: false,
            preserve_timestamps: true,
            retries: 3,
            dry_run: false,
            include: None,
            exclude: None,
        }
    }
}

impl EngineConfig {
    pub fn with_filters(mut self, include: &[String], exclude: &[String]) -> Result<Self> {
        self.include = build_globset(include)?;
        self.exclude = build_globset(exclude)?;
        Ok(self)
    }

    pub fn matches_filters(&self, rel_path: &Path) -> bool {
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

pub fn build_globset(patterns: &[String]) -> Result<Option<GlobSet>> {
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

        builder.add(
            Glob::new(&cleaned).with_context(|| format!("Invalid glob pattern: '{raw}'"))?,
        );

        if !cleaned.ends_with("/**") {
            builder.add(Glob::new(&format!("{cleaned}/**"))?);
        }

        if !anchored && !cleaned.starts_with("**/") {
            builder.add(Glob::new(&format!("**/{cleaned}"))?);
            if !cleaned.ends_with("/**") {
                builder.add(Glob::new(&format!("**/{cleaned}/**"))?);
            }
        }
    }
    Ok(Some(builder.build()?))
}
