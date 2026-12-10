pub mod core;

use core::commands::*;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            app_info,
            get_settings,
            save_settings,
            list_apps,
            scan_leftovers,
            plan_uninstall,
            uninstall_app,
            quarantine_leftovers,
            purge_leftovers,
            list_quarantine,
            restore_quarantine,
            delete_quarantine,
            prune_quarantine,
            list_startup,
            set_startup,
            open_startup_folder,
            list_features,
            set_feature,
            list_updates,
            uninstall_update,
            list_extensions,
            set_extension,
            list_packages,
            uninstall_package,
            list_history,
            clear_history,
            relaunch_elevated,
            open_in_explorer,
            is_elevated,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
