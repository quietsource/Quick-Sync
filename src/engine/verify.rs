use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::platform::open_read_sequential;

const HASH_BUF_SIZE: usize = 1024 * 1024; // 1 MiB

/// Computes the BLAKE3 hash of a file using sequential-scan hints and a 1 MiB buffer.
pub fn hash_file_blake3(path: &Path, cancel: Option<&AtomicBool>) -> Result<blake3::Hash> {
    let mut file = open_read_sequential(path)
        .with_context(|| format!("Failed to open '{}' for hashing", path.display()))?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; HASH_BUF_SIZE];

    loop {
        if let Some(flag) = cancel {
            if flag.load(Ordering::Relaxed) {
                anyhow::bail!("Operation cancelled");
            }
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize())
}

/// Verifies that `src` and `dst` have identical size and BLAKE3 hash.
pub fn verify_pair_blake3(src: &Path, dst: &Path, cancel: Option<&AtomicBool>) -> Result<bool> {
    let src_meta = std::fs::metadata(crate::platform::normalize_path(src))?;
    let dst_meta = std::fs::metadata(crate::platform::normalize_path(dst))?;
    if src_meta.len() != dst_meta.len() {
        return Ok(false);
    }
    let (h1, h2) = rayon::join(
        || hash_file_blake3(src, cancel),
        || hash_file_blake3(dst, cancel),
    );
    Ok(h1? == h2?)
}

/// Quick comparison using file size and modification timestamp (1-second tolerance for FAT/NTFS/ext4).
pub fn verify_pair_quick(src: &Path, dst: &Path) -> io::Result<bool> {
    let sm = std::fs::metadata(crate::platform::normalize_path(src))?;
    let dm = std::fs::metadata(crate::platform::normalize_path(dst))?;
    if sm.len() != dm.len() {
        return Ok(false);
    }
    match (sm.modified(), dm.modified()) {
        (Ok(st), Ok(dt)) => {
            let diff = st
                .duration_since(dt)
                .or_else(|_| dt.duration_since(st))
                .unwrap_or_default();
            Ok(diff.as_secs() <= 2)
        }
        _ => Ok(true),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct VerifyReport {
    pub files_checked: u64,
    pub bytes_checked: u64,
    pub matched: u64,
    pub mismatched: Vec<String>,
    pub missing: Vec<String>,
    pub errors: Vec<String>,
    pub elapsed_secs: f64,
}

impl VerifyReport {
    pub fn is_ok(&self) -> bool {
        self.mismatched.is_empty() && self.missing.is_empty() && self.errors.is_empty()
    }
}
