use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

/// Returns the recommended default concurrency for file transfers.
pub fn default_thread_count() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(4, 16)
}

/// Normalizes a path for OS-level I/O.
/// On Windows, applies the extended-length `\\?\` prefix to absolute paths so paths > 260 chars work seamlessly.
pub fn normalize_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        use std::ffi::OsString;
        let abs = if path.is_absolute() {
            path.to_path_buf()
        } else {
            match std::env::current_dir() {
                Ok(cwd) => cwd.join(path),
                Err(_) => return path.to_path_buf(),
            }
        };

        // Clean up any `.` or `..` components lexically before adding `\\?\`
        let cleaned = clean_path(&abs);
        let s = cleaned.to_string_lossy();
        if s.starts_with(r"\\?\") {
            return cleaned;
        }
        if let Some(unc) = s.strip_prefix(r"\\") {
            let mut out = OsString::from(r"\\?\UNC\");
            out.push(unc);
            return PathBuf::from(out);
        }
        let mut out = OsString::from(r"\\?\");
        out.push(cleaned.as_os_str());
        PathBuf::from(out)
    }
    #[cfg(not(windows))]
    {
        path.to_path_buf()
    }
}

#[cfg(windows)]
fn clean_path(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut stack = Vec::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(stack.last(), Some(Component::Normal(_))) {
                    stack.pop();
                }
            }
            other => stack.push(other),
        }
    }
    stack.iter().collect()
}

/// Opens a file for reading with sequential-scan OS hints where supported.
pub fn open_read_sequential(path: &Path) -> io::Result<File> {
    let norm = normalize_path(path);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_SEQUENTIAL_SCAN;
        OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_SEQUENTIAL_SCAN)
            .open(norm)
    }
    #[cfg(not(windows))]
    {
        OpenOptions::new().read(true).open(norm)
    }
}

/// Opens/creates a file for writing (read+write so positioned writes work cleanly).
pub fn open_write_create(path: &Path) -> io::Result<File> {
    let norm = normalize_path(path);
    OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(norm)
}

/// Lock-free positioned read that fills `buf` up to EOF and returns bytes read.
pub fn read_at_offset(file: &File, mut buf: &mut [u8], mut offset: u64) -> io::Result<usize> {
    let mut total = 0;
    while !buf.is_empty() {
        #[cfg(windows)]
        let n = {
            use std::os::windows::fs::FileExt;
            file.seek_read(buf, offset)?
        };
        #[cfg(unix)]
        let n = {
            use std::os::unix::fs::FileExt;
            file.read_at(buf, offset)?
        };
        if n == 0 {
            break;
        }
        total += n;
        offset += n as u64;
        buf = &mut buf[n..];
    }
    Ok(total)
}

/// Lock-free positioned write that writes all bytes in `buf` at `offset`.
pub fn write_all_at_offset(file: &File, mut buf: &[u8], mut offset: u64) -> io::Result<()> {
    while !buf.is_empty() {
        #[cfg(windows)]
        let n = {
            use std::os::windows::fs::FileExt;
            file.seek_write(buf, offset)?
        };
        #[cfg(unix)]
        let n = {
            use std::os::unix::fs::FileExt;
            file.write_at(buf, offset)?
        };
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "failed to write whole buffer at offset",
            ));
        }
        offset += n as u64;
        buf = &buf[n..];
    }
    Ok(())
}

/// Returns true if `a` and `b` appear to reside on the same filesystem volume.
pub fn same_volume(a: &Path, b: &Path) -> bool {
    let anc_a = existing_ancestor(a);
    let anc_b = existing_ancestor(b);
    let (Some(pa), Some(pb)) = (anc_a, anc_b) else {
        return false;
    };

    #[cfg(windows)]
    {
        match (volume_path_name(&pa), volume_path_name(&pb)) {
            (Some(va), Some(vb)) => va.eq_ignore_ascii_case(&vb),
            _ => false,
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (std::fs::metadata(&pa), std::fs::metadata(&pb)) {
            (Ok(ma), Ok(mb)) => ma.dev() == mb.dev(),
            _ => false,
        }
    }
}

fn existing_ancestor(path: &Path) -> Option<PathBuf> {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(path)
    };
    let mut cur = abs.as_path();
    loop {
        if cur.exists() {
            return Some(cur.to_path_buf());
        }
        cur = cur.parent()?;
    }
}

#[cfg(windows)]
fn volume_path_name(path: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetVolumePathNameW;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut buf = vec![0u16; 1024];
    let ok = unsafe { GetVolumePathNameW(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
    if ok == 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_threads_in_bounds() {
        let t = default_thread_count();
        assert!(t >= 4 && t <= 16);
    }

    #[test]
    fn same_volume_on_tempdir() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a.txt");
        let b = tmp.path().join("sub").join("b.txt");
        assert!(same_volume(&a, &b));
    }

    #[cfg(windows)]
    #[test]
    fn windows_normalize_adds_extended_prefix() {
        let p = Path::new(r"C:\Users\test\file.txt");
        let norm = normalize_path(p);
        assert!(norm.to_string_lossy().starts_with(r"\\?\C:\"));
    }
}
