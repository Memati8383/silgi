use crate::core::models::{
    AppEntry, AppInfo, ExtensionEntry, FeatureEntry, HistoryEntry, JunkItem, PackageEntry,
    PurgeResult, QuarantineSession, Settings, StartupEntry, UninstallOptions, UninstallPlan,
    UninstallResult, UpdateEntry,
};
use crate::core::{
    inventory, junk, paths, quarantine, safety, settings, startup, uninstall, util,
};
use tauri::{AppHandle, Emitter};

fn find_app(id: &str, cfg: &Settings) -> Result<(AppEntry, Vec<AppEntry>), String> {
    let apps = inventory::list_apps(cfg);
    let app = apps
        .iter()
        .find(|app| app.id == id)
        .cloned()
        .ok_or_else(|| "Uygulama bulunamadı. Liste yenilenmiş olabilir.".to_string())?;
    Ok((app, apps))
}

#[tauri::command]
pub fn app_info() -> AppInfo {
    AppInfo {
        name: "Silgi".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        data_dir: paths::data_dir().to_string_lossy().to_string(),
        elevated: safety::is_elevated(),
        os: "Windows".into(),
        arch: std::env::consts::ARCH.into(),
    }
}

#[tauri::command]
pub fn get_settings() -> Settings {
    settings::load()
}

#[tauri::command]
pub fn save_settings(next: Settings) -> Result<Settings, String> {
    settings::save(&next).map_err(|error| error.to_string())?;
    Ok(next)
}

#[tauri::command]
pub fn list_apps() -> Vec<AppEntry> {
    let cfg = settings::load();
    let mut apps = inventory::list_apps(&cfg);
    if !cfg.include_hidden {
        apps.retain(|app| !app.is_hidden);
    }
    apps
}

#[tauri::command]
pub fn scan_leftovers(app_id: String) -> Result<Vec<JunkItem>, String> {
    let cfg = settings::load();
    let (app, apps) = find_app(&app_id, &cfg)?;
    Ok(junk::scan_leftovers(&app, &apps))
}

#[tauri::command]
pub fn plan_uninstall(app_id: String) -> Result<UninstallPlan, String> {
    let cfg = settings::load();
    let (app, apps) = find_app(&app_id, &cfg)?;
    Ok(uninstall::build_plan(&app, &apps, &cfg))
}

#[tauri::command]
pub async fn uninstall_app(
    handle: AppHandle,
    app_id: String,
    options: UninstallOptions,
) -> Result<UninstallResult, String> {
    let cfg = settings::load();
    let (app, apps) = find_app(&app_id, &cfg)?;
    let all_apps = apps.clone();
    let app_name = app.name.clone();
    let publisher = app.publisher.clone();

    let progress_handle = handle.clone();
    let result = tokio::task::spawn_blocking(move || {
        uninstall::run(&app, &all_apps, &options, |event| {
            let _ = progress_handle.emit("uninstall-progress", &event);
        })
    })
    .await
    .map_err(|error| error.to_string())?;

    let entry = HistoryEntry {
        id: format!("history:{}", uuid::Uuid::new_v4()),
        app_id: result.app_id.clone(),
        app_name,
        publisher,
        created_at: util::now_iso(),
        status: result.status.clone(),
        item_count: result.leftovers.len(),
        size_bytes: result
            .leftovers
            .iter()
            .filter_map(|item| item.size_bytes)
            .sum(),
        quarantine_session: result.quarantine_session.clone(),
        log: if result.log.trim().is_empty() {
            None
        } else {
            Some(result.log.clone())
        },
    };
    let _ = settings::add_history(entry);
    let _ = handle.emit("uninstall-finished", &result);
    Ok(result)
}

#[tauri::command]
pub fn quarantine_leftovers(
    app_id: String,
    items: Vec<JunkItem>,
) -> Result<QuarantineSession, String> {
    let cfg = settings::load();
    let (app, apps) = find_app(&app_id, &cfg)?;
    let requested: std::collections::HashSet<String> =
        items.into_iter().map(|item| item.id).collect();
    let verified: Vec<JunkItem> = junk::scan_leftovers(&app, &apps)
        .into_iter()
        .filter(|item| requested.contains(&item.id) && !item.protected)
        .collect();
    if verified.is_empty() {
        return Err("Seçilen öğeler artık mevcut değil.".into());
    }
    quarantine::quarantine(&app, &verified).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn purge_leftovers(app_id: String, items: Vec<JunkItem>) -> Result<PurgeResult, String> {
    let cfg = settings::load();
    let (app, apps) = find_app(&app_id, &cfg)?;
    let requested: std::collections::HashSet<String> =
        items.into_iter().map(|item| item.id).collect();
    let verified: Vec<JunkItem> = junk::scan_leftovers(&app, &apps)
        .into_iter()
        .filter(|item| requested.contains(&item.id) && !item.protected)
        .collect();
    if verified.is_empty() {
        return Err("Seçilen öğeler artık mevcut değil.".into());
    }
    Ok(quarantine::purge(&app, &verified))
}

#[tauri::command]
pub fn list_quarantine() -> Vec<QuarantineSession> {
    quarantine::list_sessions()
}

#[tauri::command]
pub fn restore_quarantine(id: String) -> Result<Vec<String>, String> {
    quarantine::restore(&id).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn delete_quarantine(id: String) -> Result<(), String> {
    quarantine::delete_session(&id).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn prune_quarantine(days: u32) -> Result<usize, String> {
    let cutoff = chrono::Local::now() - chrono::Duration::days(days as i64);
    let mut removed = 0;
    for session in quarantine::list_sessions() {
        let Ok(created) = chrono::DateTime::parse_from_rfc3339(&session.created_at) else {
            continue;
        };
        if created.with_timezone(&chrono::Local) < cutoff
            && quarantine::delete_session(&session.id).is_ok()
        {
            removed += 1;
        }
    }
    Ok(removed)
}

#[tauri::command]
pub fn list_startup() -> Vec<StartupEntry> {
    startup::list_startup()
}

#[tauri::command]
pub fn set_startup(id: String, enabled: bool) -> Result<(), String> {
    startup::toggle_startup(&id, enabled).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn open_startup_folder(path: String) {
    startup::open_folder(&path);
}

#[tauri::command]
pub fn list_features() -> Result<Vec<FeatureEntry>, String> {
    inventory::features::list_features().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn set_feature(name: String, enabled: bool) -> Result<String, String> {
    inventory::features::set_feature(&name, enabled).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn list_updates() -> Result<Vec<UpdateEntry>, String> {
    inventory::features::list_updates().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn uninstall_update(kb: String) -> Result<String, String> {
    let number = kb
        .trim()
        .trim_start_matches("KB")
        .trim_start_matches("kb")
        .to_string();
    if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit()) {
        return Err("Geçersiz güncelleme numarası.".into());
    }
    let outcome = util::run_command_line(
        &format!("wusa.exe /uninstall /kb:{number} /quiet /norestart"),
        None,
        true,
        std::time::Duration::from_secs(900),
    )
    .map_err(|error| error.to_string())?;
    let mut log = outcome.output;
    if outcome.timed_out {
        log.push_str("\nKomut zaman aşımına uğradı.");
    }
    Ok(log)
}

#[tauri::command]
pub fn list_extensions() -> Vec<ExtensionEntry> {
    inventory::extensions::list_extensions()
}

#[tauri::command]
pub fn set_extension(id: String, enabled: bool) -> Result<(), String> {
    inventory::extensions::set_extension_enabled(&id, enabled).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn list_packages() -> Vec<PackageEntry> {
    inventory::packages::list_packages()
}

#[tauri::command]
pub fn uninstall_package(manager: String, name: String) -> Result<String, String> {
    let command = match manager.to_ascii_lowercase().as_str() {
        "scoop" => format!("scoop uninstall {name}"),
        "chocolatey" | "choco" => format!("choco uninstall {name} -y"),
        other => return Err(format!("bilinmeyen paket yöneticisi: {other}")),
    };
    let outcome = util::run_command_line(
        &command,
        None,
        false,
        std::time::Duration::from_secs(900),
    )
    .map_err(|error| error.to_string())?;
    let mut log = outcome.output;
    if outcome.timed_out {
        log.push_str("\nKomut zaman aşımına uğradı.");
    }
    Ok(log)
}

#[tauri::command]
pub fn list_history() -> Vec<HistoryEntry> {
    settings::load_history()
}

#[tauri::command]
pub fn clear_history() -> Result<(), String> {
    settings::clear_history().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn relaunch_elevated() -> Result<bool, String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let script = format!(
        "Start-Process -FilePath {} -Verb RunAs",
        format!("'{}'", exe.to_string_lossy().replace('\'', "''"))
    );
    util::powershell(&script).map_err(|error| error.to_string())?;
    std::process::exit(0);
}

#[tauri::command]
pub fn open_in_explorer(path: String) {
    let _ = util::run_command_line(
        &format!("explorer.exe \"{}\"", path.replace('"', "")),
        None,
        true,
        std::time::Duration::from_secs(5),
    );
}

#[tauri::command]
pub fn is_elevated() -> bool {
    safety::is_elevated()
}
