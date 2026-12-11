mod fs_ops;
mod shell_ext;
mod tags;
mod transfers;

#[tauri::command]
fn get_startup_path() -> Option<String> {
    std::env::args().nth(1).filter(|p| std::path::Path::new(p).exists())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            #[cfg(target_os = "windows")]
            {
                use tauri::Manager;
                if let Some(window) = app.get_webview_window("main") {
                    // Pure neutral charcoal Windows 11 Acrylic blur
                    let _ = window_vibrancy::apply_acrylic(&window, Some((20, 20, 20, 175)))
                        .or_else(|_| window_vibrancy::apply_mica(&window, Some(true)));
                    // Safety fallback: ensure window is always shown even if JS show() is delayed
                    let w_clone = window.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(600));
                        let _ = w_clone.show();
                    });
                }
            }
            Ok(())
        })
        .manage(transfers::TransferManagerState::default())
        .invoke_handler(tauri::generate_handler![
            get_startup_path,
            fs_ops::get_system_threads,
            fs_ops::list_drives,
            fs_ops::get_quick_access,
            fs_ops::list_directory,
            fs_ops::create_folder,
            fs_ops::create_file,
            fs_ops::rename_item,
            fs_ops::delete_items,
            fs_ops::list_trash,
            fs_ops::restore_trash_items,
            fs_ops::purge_trash_items,
            fs_ops::empty_trash,
            fs_ops::open_item,
            fs_ops::run_as_admin,
            fs_ops::open_terminal_as_admin,
            fs_ops::create_desktop_shortcut,
            fs_ops::get_file_icons,
            fs_ops::open_recycle_bin,
            fs_ops::open_in_terminal,
            tags::get_tag_store,
            tags::create_tag,
            tags::toggle_item_tag,
            shell_ext::get_shell_context_menu,
            shell_ext::invoke_shell_menu_item,
            shell_ext::is_default_file_manager,
            shell_ext::set_default_file_manager,
            transfers::start_transfer,
            transfers::start_sync,
            transfers::start_verify,
            transfers::start_delete,
            transfers::start_compress,
            transfers::start_extract,
            transfers::start_empty_trash,
            transfers::start_purge_trash,
            transfers::start_restore_trash,
            transfers::cancel_transfer,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Quick Sync Files");
}
