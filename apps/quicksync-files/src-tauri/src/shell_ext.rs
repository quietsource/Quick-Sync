use std::process::Command;

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ShellMenuItem {
    pub id: String,
    pub label: String,
    pub command: String,
}

/// Returns registered OS shell context menu entries (e.g. "Open with Code", Git Bash, etc.)
#[tauri::command]
pub fn get_shell_context_menu(is_dir: bool, is_background: bool) -> Vec<ShellMenuItem> {
    #[cfg(windows)]
    {
        read_windows_shell_menu(is_dir, is_background)
    }
    #[cfg(not(windows))]
    {
        let _ = (is_dir, is_background);
        read_linux_shell_menu()
    }
}

/// Executes a registered shell context menu command against `target_path`.
#[tauri::command]
pub fn invoke_shell_menu_item(command_template: String, target_path: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let expanded = command_template
            .replace("%1", &target_path)
            .replace("%V", &target_path)
            .replace("%L", &target_path)
            .replace("%W", &target_path);
        Command::new("cmd")
            .args(["/C", "start", "", &expanded])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .or_else(|_| {
                Command::new("cmd")
                    .args(["/C", &expanded])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
            })
            .map_err(|e| format!("Failed to launch shell action: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let expanded = command_template.replace("%f", &target_path).replace("%F", &target_path);
        Command::new("sh")
            .args(["-c", &expanded])
            .spawn()
            .map_err(|e| format!("Failed to launch action: {e}"))?;
        Ok(())
    }
}

/// Checks if Quick Sync Files is registered as the user's default folder handler on Windows.
#[tauri::command]
pub fn is_default_file_manager() -> bool {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(key) = hkcu.open_subkey(r"Software\Classes\Folder\shell\open\command") {
            if let Ok(val) = key.get_value::<String, _>("") {
                return val.to_lowercase().contains("quicksync-files");
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Registers or unregisters Quick Sync Files as the user's default folder handler on Windows
/// (reversible, no admin rights required, same HKCU mechanism as the Files app).
#[tauri::command]
pub fn set_default_file_manager(enable: bool) -> Result<bool, String> {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let subkey = r"Software\Classes\Folder\shell\open\command";
        if enable {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let cmd = format!("\"{}\" \"%1\"", exe.display());
            let (key, _) = hkcu.create_subkey(subkey).map_err(|e| e.to_string())?;
            key.set_value("", &cmd).map_err(|e| e.to_string())?;
            Ok(true)
        } else {
            let _ = hkcu.delete_subkey_all(r"Software\Classes\Folder\shell\open");
            Ok(false)
        }
    }
    #[cfg(not(windows))]
    {
        let _ = enable;
        Err("Default file manager hook is Windows-specific; use xdg-mime on Linux.".into())
    }
}

#[cfg(windows)]
fn read_windows_shell_menu(is_dir: bool, is_background: bool) -> Vec<ShellMenuItem> {
    use std::collections::HashSet;
    use winreg::enums::*;
    use winreg::{RegKey, HKEY};

    let mut items = Vec::new();
    let mut seen = HashSet::new();

    let paths: Vec<(HKEY, &str)> = if is_background {
        vec![
            (HKEY_CURRENT_USER, r"Software\Classes\Directory\Background\shell"),
            (HKEY_CLASSES_ROOT, r"Directory\Background\shell"),
        ]
    } else if is_dir {
        vec![
            (HKEY_CURRENT_USER, r"Software\Classes\Directory\shell"),
            (HKEY_CLASSES_ROOT, r"Directory\shell"),
        ]
    } else {
        vec![
            (HKEY_CURRENT_USER, r"Software\Classes\*\shell"),
            (HKEY_CLASSES_ROOT, r"*\shell"),
        ]
    };

    for (root_hkey, sub) in paths {
        let root = RegKey::predef(root_hkey);
        let Ok(shell_key) = root.open_subkey(sub) else {
            continue;
        };
        for name in shell_key.enum_keys().flatten() {
            let Ok(entry_key) = shell_key.open_subkey(&name) else {
                continue;
            };
            // Skip legacy/hidden entries
            if entry_key.get_value::<String, _>("LegacyDisable").is_ok()
                || entry_key.get_value::<String, _>("ProgrammaticAccessOnly").is_ok()
            {
                continue;
            }
            let Ok(cmd_key) = entry_key.open_subkey("command") else {
                continue;
            };
            let Ok(command) = cmd_key.get_value::<String, _>("") else {
                continue;
            };
            if command.trim().is_empty() {
                continue;
            }
            let raw_label = entry_key
                .get_value::<String, _>("MUIVerb")
                .or_else(|_| entry_key.get_value::<String, _>(""))
                .unwrap_or_else(|_| name.clone());
            // Skip indirect DLL resource strings (@shell32.dll,...)
            if raw_label.starts_with('@') {
                continue;
            }
            let label = raw_label.replace('&', "");
            if seen.insert(label.to_lowercase()) {
                items.push(ShellMenuItem {
                    id: format!("{sub}\\{name}"),
                    label,
                    command,
                });
            }
            if items.len() >= 12 {
                break;
            }
        }
    }
    items
}

#[cfg(not(windows))]
fn read_linux_shell_menu() -> Vec<ShellMenuItem> {
    let mut items = Vec::new();
    for (bin, label, cmd) in [
        ("code", "Open with VS Code", "code \"%f\""),
        ("xdg-open", "Open with Default App", "xdg-open \"%f\""),
    ] {
        if Command::new("which").arg(bin).output().map(|o| o.status.success()).unwrap_or(false) {
            items.push(ShellMenuItem {
                id: bin.to_string(),
                label: label.to_string(),
                command: cmd.to_string(),
            });
        }
    }
    items
}
