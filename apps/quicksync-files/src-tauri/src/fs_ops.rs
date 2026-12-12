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

#[derive(Debug, Clone, Serialize)]
pub struct TrashEntry {
    pub id: String,
    pub name: String,
    pub original_parent: String,
    pub deleted_ms: i64,
}

#[tauri::command]
pub fn delete_items(paths: Vec<String>) -> Result<u64, String> {
    let count = paths.len() as u64;
    trash::delete_all(&paths).map_err(|e| format!("Failed to move items to Recycle Bin: {e}"))?;
    Ok(count)
}

#[tauri::command]
pub fn list_trash() -> Result<Vec<TrashEntry>, String> {
    // Run on a fresh thread so Windows COM initializes cleanly as STA (avoiding WebView2 apartment conflicts)
    let items = std::thread::spawn(trash::os_limited::list)
        .join()
        .map_err(|_| "Recycle Bin worker thread panicked".to_string())?
        .map_err(|e| format!("Failed to list Recycle Bin: {e}"))?;
    let mut out: Vec<TrashEntry> = items
        .into_iter()
        .map(|it| TrashEntry {
            id: it.id.to_string_lossy().to_string(),
            name: it.name.to_string_lossy().to_string(),
            original_parent: it.original_parent.to_string_lossy().to_string(),
            deleted_ms: it.time_deleted * 1000,
        })
        .collect();
    out.sort_by(|a, b| b.deleted_ms.cmp(&a.deleted_ms));
    Ok(out)
}

#[tauri::command]
pub fn restore_trash_items(ids: Vec<String>) -> Result<u64, String> {
    let items = trash::os_limited::list().map_err(|e| e.to_string())?;
    let matched: Vec<_> = items
        .into_iter()
        .filter(|it| ids.contains(&it.id.to_string_lossy().to_string()))
        .collect();
    let count = matched.len() as u64;
    if !matched.is_empty() {
        trash::os_limited::restore_all(matched).map_err(|e| format!("Failed to restore: {e}"))?;
    }
    Ok(count)
}

#[tauri::command]
pub fn purge_trash_items(ids: Vec<String>) -> Result<u64, String> {
    let items = trash::os_limited::list().map_err(|e| e.to_string())?;
    let matched: Vec<_> = items
        .into_iter()
        .filter(|it| ids.contains(&it.id.to_string_lossy().to_string()))
        .collect();
    let count = matched.len() as u64;
    if !matched.is_empty() {
        trash::os_limited::purge_all(matched).map_err(|e| format!("Failed to permanently delete: {e}"))?;
    }
    Ok(count)
}

#[tauri::command]
pub fn empty_trash() -> Result<u64, String> {
    let items = trash::os_limited::list().map_err(|e| e.to_string())?;
    let count = items.len() as u64;
    if !items.is_empty() {
        trash::os_limited::purge_all(items).map_err(|e| format!("Failed to empty Recycle Bin: {e}"))?;
    }
    Ok(count)
}

#[tauri::command]
pub fn open_item(path: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        Command::new("cmd")
            .args(["/C", "start", "", &path])
            .creation_flags(CREATE_NO_WINDOW)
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
pub fn run_as_admin(path: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let escaped = path.replace('\'', "''");
        Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &format!("Start-Process -FilePath '{escaped}' -Verb RunAs"),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("pkexec")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn open_terminal_as_admin(dir: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let escaped = dir.replace('\'', "''");
        let ps = format!(
            "if (Get-Command wt -ErrorAction SilentlyContinue) {{ Start-Process wt -ArgumentList '-d', '{escaped}' -Verb RunAs }} else {{ Start-Process powershell -ArgumentList '-NoExit', '-Command', \"Set-Location -LiteralPath '{escaped}'\" -Verb RunAs }}"
        );
        Command::new("powershell.exe")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("pkexec")
            .args(["x-terminal-emulator"])
            .current_dir(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn create_desktop_shortcut(target_path: String) -> Result<String, String> {
    let target = Path::new(&target_path);
    let name = target
        .file_stem()
        .or_else(|| target.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "Shortcut".to_string());
    let desktop = dirs::desktop_dir().ok_or("Could not locate Desktop folder")?;

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let lnk_path = desktop.join(format!("{name}.lnk"));
        let esc_lnk = lnk_path.to_string_lossy().replace('\'', "''");
        let esc_target = target_path.replace('\'', "''");
        let esc_dir = target
            .parent()
            .map(|p| p.to_string_lossy().replace('\'', "''"))
            .unwrap_or_default();
        let ps = format!(
            "$ws = New-Object -ComObject WScript.Shell; $s = $ws.CreateShortcut('{esc_lnk}'); $s.TargetPath = '{esc_target}'; if ('{esc_dir}' -ne '') {{ $s.WorkingDirectory = '{esc_dir}' }}; $s.Save()"
        );
        let status = Command::new("powershell.exe")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("Failed to create Desktop shortcut".to_string());
        }
        Ok(lnk_path.to_string_lossy().to_string())
    }

    #[cfg(unix)]
    {
        let link_path = desktop.join(&name);
        std::os::unix::fs::symlink(target, &link_path).map_err(|e| e.to_string())?;
        Ok(link_path.to_string_lossy().to_string())
    }
}

#[tauri::command]
pub fn get_file_icons(paths: Vec<String>) -> std::collections::HashMap<String, String> {
    use std::collections::HashMap;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::sync::{Mutex, OnceLock};
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        static ICON_CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
        let cache = ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));

        let mut result = HashMap::new();
        let mut missing = Vec::new();
        {
            let guard = cache.lock().unwrap();
            for p in &paths {
                if let Some(data_url) = guard.get(p) {
                    result.insert(p.clone(), data_url.clone());
                } else {
                    missing.push(p.clone());
                }
            }
        }

        if !missing.is_empty() {
            // Limit batch size to keep UI ultra-responsive
            let batch: Vec<String> = missing.into_iter().take(40).collect();
            let joined = batch
                .iter()
                .map(|p| format!("'{}'", p.replace('\'', "''")))
                .collect::<Vec<_>>()
                .join(",");

            let ps = format!(
                "Add-Type -AssemblyName System.Drawing; $out = @{{}}; foreach ($p in @({joined})) {{ try {{ if (Test-Path -LiteralPath $p) {{ $ic = [System.Drawing.Icon]::ExtractAssociatedIcon($p); if ($ic) {{ $bmp = $ic.ToBitmap(); $ms = New-Object System.IO.MemoryStream; $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png); $out[$p] = 'data:image/png;base64,' + [Convert]::ToBase64String($ms.ToArray()); $ms.Dispose(); $bmp.Dispose(); $ic.Dispose() }} }} }} catch {{}} }}; $out | ConvertTo-Json -Compress"
            );

            if let Ok(output) = Command::new("powershell.exe")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                if output.status.success() {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    if let Ok(parsed) = serde_json::from_str::<HashMap<String, String>>(stdout.trim()) {
                        let mut guard = cache.lock().unwrap();
                        for (k, v) in parsed {
                            guard.insert(k.clone(), v.clone());
                            result.insert(k, v);
                        }
                    }
                }
            }
        }
        result
    }
    #[cfg(not(windows))]
    {
        let _ = paths;
        HashMap::new()
    }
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
