pub mod core;

use core::commands::*;

/// Structured logs land in the data directory so a bug report can include
/// them. `SILGI_LOG` overrides the level (e.g. `SILGI_LOG=debug`).
fn init_logging() {
    use tracing_subscriber::EnvFilter;
    let filter = EnvFilter::try_from_env("SILGI_LOG").unwrap_or_else(|_| EnvFilter::new("info"));

    let logs_dir = core::paths::logs_dir();
    let log_path = logs_dir.join("silgi.log");

    // Keep the log bounded: rotate once past 5 MB so a long-lived install can
    // never fill the disk. The previous generation is replaced, not kept, so
    // the directory holds at most two log files.
    const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;
    if std::fs::metadata(&log_path).map(|m| m.len()).unwrap_or(0) > MAX_LOG_BYTES {
        let _ = std::fs::remove_file(logs_dir.join("silgi.log.1"));
        let _ = std::fs::rename(&log_path, logs_dir.join("silgi.log.1"));
    }

    // `run-<uuid>.log` files are removed per run, but a crash can strand them.
    // Sweep anything older than a day on startup.
    if let Ok(entries) = std::fs::read_dir(&logs_dir) {
        let cutoff = std::time::SystemTime::now() - std::time::Duration::from_secs(24 * 60 * 60);
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("run-") && name.ends_with(".log") {
                let stale = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .map(|t| t < cutoff)
                    .unwrap_or(false);
                if stale {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }

    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path);
    let (writer, _guard) = match file {
        Ok(file) => tracing_appender::non_blocking(file),
        Err(_) => tracing_appender::non_blocking(std::io::sink()),
    };
    // The guard must outlive the process or buffered records are dropped.
    std::mem::forget(_guard);
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(writer)
        .with_ansi(false)
        .try_init();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_logging();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|_app| {
            // Honor the auto-prune setting once per launch: sessions older
            // than the configured window are deleted before the UI lists them.
            let cfg = crate::core::settings::load();
            if cfg.auto_prune_quarantine {
                let cutoff =
                    chrono::Local::now() - chrono::Duration::days(cfg.quarantine_days as i64);
                for session in crate::core::quarantine::list_sessions() {
                    let Ok(created) = chrono::DateTime::parse_from_rfc3339(&session.created_at)
                    else {
                        continue;
                    };
                    if created.with_timezone(&chrono::Local) < cutoff {
                        let _ = crate::core::quarantine::delete_session(&session.id);
                    }
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            get_settings,
            save_settings,
            list_apps,
            scan_leftovers,
            plan_uninstall,
            plan_batch,
            uninstall_app,
            uninstall_batch,
            quarantine_leftovers,
            purge_leftovers,
            force_clean,
            list_app_processes,
            close_app_process,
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
            remove_extension,
            list_packages,
            uninstall_package,
            list_history,
            clear_history,
            export_report,
            write_text_file,
            check_for_update,
            monitor_install,
            list_monitor_sessions,
            delete_monitor_session,
            monitor_leftovers,
            relaunch_elevated,
            open_in_explorer,
            is_elevated,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
