use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

use quicksync_core::platform::normalize_path;
use serde::Serialize;
use sysinfo::Disks;

#[derive(Debug, Clone, Serialize)]
pub struct DriveInfo {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub is_removable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct QuickAccessItem {
    pub id: String,
    pub label: String,
    pub path: String,
    pub icon: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified_ms: u64,
    pub extension: String,
    pub is_hidden: bool,
}

#[tauri::command]
pub fn get_system_threads() -> usize {
    quicksync_core::platform::default_thread_count()
}

#[tauri::command]
pub fn list_drives() -> Vec<DriveInfo> {
    let disks = Disks::new_with_refreshed_list();
    let mut out = Vec::new();
    for d in disks.list() {
        let total = d.total_space();
        let avail = d.available_space();
        let mount = d.mount_point().to_string_lossy().to_string();
        let raw_name = d.name().to_string_lossy().to_string();
        let name = if raw_name.trim().is_empty() {
            format!("Local Disk ({})", mount.trim_end_matches('\\'))
        } else {
            format!("{} ({})", raw_name.trim(), mount.trim_end_matches('\\'))
        };
        out.push(DriveInfo {
            name,
            mount_point: mount,
            file_system: d.file_system().to_string_lossy().to_string(),
            total_bytes: total,
            available_bytes: avail,
            used_bytes: total.saturating_sub(avail),
            is_removable: d.is_removable(),
        });
    }
    out.sort_by(|a, b| a.mount_point.cmp(&b.mount_point));
    out
}

#[tauri::command]
pub fn get_quick_access() -> Vec<QuickAccessItem> {
    let mut items = Vec::new();
    let entries: Vec<(&str, &str, Option<PathBuf>, &str)> = vec![
        ("home", "Home", dirs::home_dir(), "home"),
        ("desktop", "Desktop", dirs::desktop_dir(), "monitor"),
        ("downloads", "Downloads", dirs::download_dir(), "download"),
        ("documents", "Documents", dirs::document_dir(), "file-text"),
        ("pictures", "Pictures", dirs::picture_dir(), "image"),
        ("videos", "Videos", dirs::video_dir(), "film"),
        ("music", "Music", dirs::audio_dir(), "music"),
    ];
    for (id, label, path_opt, icon) in entries {
        if let Some(p) = path_opt {
            if p.exists() {
                items.push(QuickAccessItem {
                    id: id.to_string(),
                    label: label.to_string(),
                    path: p.to_string_lossy().to_string(),
                    icon: icon.to_string(),
                });
            }
        }
    }
    items
}

#[tauri::command]
pub fn list_directory(path: String, show_hidden: bool) -> Result<Vec<FileEntry>, String> {
    let dir = Path::new(&path);
    let read_dir = fs::read_dir(normalize_path(dir))
        .map_err(|e| format!("Cannot read '{}': {e}", dir.display()))?;

    let mut entries = Vec::new();
    for item in read_dir.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        let entry_path = dir.join(&name);
        let meta = match item.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };

        let is_hidden = is_file_hidden(&name, &meta);
        if is_hidden && !show_hidden {
            continue;
        }

        let is_dir = meta.is_dir();
        let size = if is_dir { 0 } else { meta.len() };
        let modified_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let extension = if is_dir {
            String::new()
        } else {
            entry_path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default()
        };

        entries.push(FileEntry {
            name,
            path: entry_path.to_string_lossy().to_string(),
            is_dir,
            size,
            modified_ms,
            extension,
            is_hidden,
        });
    }

    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(entries)
}

fn is_file_hidden(name: &str, meta: &fs::Metadata) -> bool {
    if name.starts_with('.') {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
        const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
        let attrs = meta.file_attributes();
        (attrs & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM)) != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

#[tauri::command]
pub fn create_folder(parent: String, name: String) -> Result<String, String> {
    let target = Path::new(&parent).join(name.trim());
    fs::create_dir_all(normalize_path(&target)).map_err(|e| e.to_string())?;
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
pub fn create_file(parent: String, name: String) -> Result<String, String> {
    let target = Path::new(&parent).join(name.trim());
    fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(normalize_path(&target))
        .map_err(|e| e.to_string())?;
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
pub fn rename_item(path: String, new_name: String) -> Result<String, String> {
    let src = Path::new(&path);
    let parent = src.parent().ok_or("Cannot determine parent folder")?;
    let dst = parent.join(new_name.trim());
    fs::rename(normalize_path(src), normalize_path(&dst)).map_err(|e| e.to_string())?;
    Ok(dst.to_string_lossy().to_string())
}

#[tauri::command]
pub fn delete_items(paths: Vec<String>) -> Result<u64, String> {
    let mut deleted = 0u64;
    for p in paths {
        let path = Path::new(&p);
        let norm = normalize_path(path);
        if path.is_dir() {
            fs::remove_dir_all(&norm).map_err(|e| format!("Failed to delete '{p}': {e}"))?;
        } else if path.exists() {
            fs::remove_file(&norm).map_err(|e| format!("Failed to delete '{p}': {e}"))?;
        }
        deleted += 1;
    }
    Ok(deleted)
}

#[tauri::command]
pub fn open_item(path: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        Command::new("cmd")
            .args(["/C", "start", "", &path])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn open_recycle_bin() -> Result<(), String> {
    #[cfg(windows)]
    {
        Command::new("explorer.exe")
            .arg("shell:RecycleBinFolder")
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        let trash = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Trash")
            .join("files");
        Command::new("xdg-open")
            .arg(trash)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn open_in_terminal(dir: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        if Command::new("wt").args(["-d", &dir]).spawn().is_err() {
            Command::new("powershell")
                .args(["-NoExit", "-Command", &format!("Set-Location -LiteralPath '{dir}'")])
                .spawn()
                .map_err(|e| e.to_string())?;
        }
    }
    #[cfg(target_os = "linux")]
    {
        for term in ["x-terminal-emulator", "gnome-terminal", "konsole", "alacritty", "xterm"] {
            if Command::new(term).current_dir(&dir).spawn().is_ok() {
                return Ok(());
            }
        }
        return Err("No terminal emulator found".to_string());
    }
    Ok(())
}
