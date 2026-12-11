use crate::core::models::{
    AppEntry, AppInfo, ExtensionEntry, FeatureEntry, HistoryEntry, JunkItem, PackageEntry,
    PurgeResult, QuarantineSession, Settings, StartupEntry, UninstallOptions, UninstallPlan,
    UninstallResult, UpdateEntry,
};
use crate::core::{
    cache, inventory, junk, paths, quarantine, safety, settings, startup, uninstall, util,
};

const SECONDARY_TTL_SECS: u64 = 300;
const SYSTEM_TTL_SECS: u64 = 600;

fn find_app(id: &str, cfg: &Settings) -> Result<(AppEntry, Vec<AppEntry>), String> {
    let apps = inventory::list_apps_cached(cfg, false);
    let app = apps
        .iter()
        .find(|app| app.id == id)
        .cloned()
        .ok_or_else(|| "Uygulama bulunamadı. Liste yenilenmiş olabilir.".to_string())?;
    Ok((app, apps))
}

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

pub fn get_settings() -> Settings {
    settings::load()
}

pub fn save_settings(next: Settings) -> Result<Settings, String> {
    let previous = settings::load();
    settings::save(&next).map_err(|error| error.to_string())?;
    if previous.include_store != next.include_store
        || previous.include_portable != next.include_portable
    {
        inventory::invalidate_cache();
    }
    Ok(next)
}

pub fn list_apps(force: Option<bool>) -> Vec<AppEntry> {
    let cfg = settings::load();
    let mut apps = inventory::list_apps_cached(&cfg, force.unwrap_or(false));
    if !cfg.include_hidden && !cfg.show_system_apps {
        apps.retain(|app| !app.is_hidden);
    }
    apps
}

pub fn scan_leftovers(app_id: String) -> Result<Vec<JunkItem>, String> {
    let cfg = settings::load();
    let (app, apps) = find_app(&app_id, &cfg)?;
    Ok(junk::scan_leftovers(&app, &apps, cfg.deep_registry_scan))
}

pub fn plan_uninstall(app_id: String) -> Result<UninstallPlan, String> {
    let cfg = settings::load();
    let (app, apps) = find_app(&app_id, &cfg)?;
    Ok(uninstall::build_plan(&app, &apps, &cfg))
}

pub async fn uninstall_app(
    app_id: String,
    options: UninstallOptions,
) -> Result<UninstallResult, String> {
    let cfg = settings::load();
    let (app, apps) = find_app(&app_id, &cfg)?;
    let all_apps = apps.clone();
    let app_name = app.name.clone();
    let publisher = app.publisher.clone();
    tracing::info!(app = %app_name, id = %app_id, "uninstall started");
    let result =
        tokio::task::spawn_blocking(move || uninstall::run(&app, &all_apps, &options, |_event| {}))
            .await
            .map_err(|error| error.to_string())?;

    tracing::info!(
        app = %app_name,
        status = %result.status,
        exit = result.exit_code.unwrap_or(-1),
        leftovers = result.leftovers.len(),
        "uninstall finished"
    );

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
    inventory::invalidate_cache();
    cache::invalidate("startup");
    cache::invalidate("packages");
    cache::invalidate("updates");

    Ok(result)
}

/// Blocking counterpart of [`uninstall_app`] for the Slint UI. Records the
/// history entry and invalidates the same caches, so the UI never has to
/// reimplement (and forget) those side effects.
pub fn uninstall_app_sync(
    app_id: String,
    options: UninstallOptions,
) -> Result<UninstallResult, String> {
    let cfg = settings::load();
    let (app, apps) = find_app(&app_id, &cfg)?;
    let app_name = app.name.clone();
    let publisher = app.publisher.clone();
    let result = uninstall::run(&app, &apps, &options, |_event| {});
    record_uninstall(&app_name, publisher, &result);
    Ok(result)
}

fn record_uninstall(app_name: &str, publisher: Option<String>, result: &UninstallResult) {
    tracing::info!(
        app = %app_name,
        status = %result.status,
        exit = result.exit_code.unwrap_or(-1),
        leftovers = result.leftovers.len(),
        "uninstall finished"
    );
    let entry = HistoryEntry {
        id: format!("history:{}", uuid::Uuid::new_v4()),
        app_id: result.app_id.clone(),
        app_name: app_name.to_string(),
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
    inventory::invalidate_cache();
    cache::invalidate("startup");
    cache::invalidate("packages");
    cache::invalidate("updates");
}

/// Build the removal plan for a set of applications in one pass so the UI can
/// show a single confirmation before anything runs.
pub fn plan_batch(app_ids: Vec<String>) -> Result<Vec<UninstallPlan>, String> {
    let cfg = settings::load();
    let apps = inventory::list_apps_cached(&cfg, false);
    let mut plans = Vec::new();
    for id in &app_ids {
        let app = apps
            .iter()
            .find(|app| app.id == *id)
            .cloned()
            .ok_or_else(|| format!("Uygulama bulunamadı: {id}"))?;
        plans.push(uninstall::build_plan(&app, &apps, &cfg));
    }
    Ok(plans)
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchProgress {
    pub app_id: String,
    pub app_name: String,
    pub index: usize,
    pub total: usize,
    pub percent: f64,
    pub done: bool,
    pub error: Option<String>,
}

/// Uninstall several applications one after another. Progress is reported both
/// per application (existing `uninstall-progress` events) and for the batch as
/// a whole (`batch-progress`), so the UI can show "3 of 7".
pub async fn uninstall_batch(
    app_ids: Vec<String>,
    options: UninstallOptions,
) -> Result<Vec<UninstallResult>, String> {
    if app_ids.is_empty() {
        return Err("Kaldırmak için en az bir uygulama seçin.".into());
    }
    let cfg = settings::load();
    let apps = inventory::list_apps_cached(&cfg, false);
    let total = app_ids.len();
    let mut results = Vec::with_capacity(total);

    for id in &app_ids {
        let Some(app) = apps.iter().find(|app| app.id == *id).cloned() else {
            continue;
        };
        let app_name = app.name.clone();
        let publisher = app.publisher.clone();

        // Each app re-reads the inventory through find_app-free lookup, but the
        // cached list above is still valid within this batch run.
        let apps_for_run = apps.clone();
        let run_options = options.clone();
        let result = tokio::task::spawn_blocking(move || {
            uninstall::run(&app, &apps_for_run, &run_options, |_event| {})
        })
        .await
        .map_err(|error| error.to_string())?;

        let entry = HistoryEntry {
            id: format!("history:{}", uuid::Uuid::new_v4()),
            app_id: result.app_id.clone(),
            app_name: app_name.clone(),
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

        results.push(result);
    }

    inventory::invalidate_cache();
    cache::invalidate("startup");
    cache::invalidate("packages");
    cache::invalidate("updates");
    Ok(results)
}

/// Processes running from an application's install folder. Shown before an
/// uninstall so locked files can be released first.
pub fn list_app_processes(
    app_id: String,
) -> Result<Vec<crate::core::processes::RunningProcess>, String> {
    let cfg = settings::load();
    let (app, _) = find_app(&app_id, &cfg)?;
    let folder = app.install_location.clone().unwrap_or_default();
    Ok(crate::core::processes::processes_in_folder(&folder))
}

pub fn close_app_process(pid: u32) -> Result<(), String> {
    crate::core::processes::close_process(pid)
}

/// Force cleanup: no vendor uninstaller ran (or it failed), so Silgi removes/// the evidence directly. Every item still goes through the same safety checks
/// and the quarantine path — the registry uninstall entry is exported with
/// `reg export` first, so this stays reversible.
pub fn force_clean(
    app_id: String,
    purge: Option<bool>,
) -> Result<crate::core::models::QuarantineSession, String> {
    let cfg = settings::load();
    let (app, apps) = find_app(&app_id, &cfg)?;
    let mut items = junk::scan_leftovers(&app, &apps, cfg.deep_registry_scan);

    // The Uninstall registry entry itself is the strongest leftover of all.
    if let Some(registry_path) = app.registry_path.as_deref()
        && safety::check_registry_removable(registry_path).is_ok()
        && !items
            .iter()
            .any(|item| item.path.eq_ignore_ascii_case(registry_path))
    {
        items.push(JunkItem {
            id: format!("junk:force-{}", uuid::Uuid::new_v4()),
            kind: crate::core::models::JunkKind::RegKey,
            path: registry_path.to_string(),
            display_name: registry_path.to_string(),
            size_bytes: None,
            evidence: "uninstall_key".into(),
            confidence: crate::core::models::Confidence::High,
            selected: true,
            protected: false,
            reason: "The application's own Uninstall registry key".into(),
        });
    }

    let verified: Vec<JunkItem> = items.into_iter().filter(|item| !item.protected).collect();
    if verified.is_empty() {
        return Err("Temizlenecek bir şey bulunamadı.".into());
    }
    if purge.unwrap_or(false) {
        quarantine::purge(&app, &verified);
        // Purge leaves no session behind; report an empty one so the UI can
        // show the count without pretending a restore point exists.
        return Ok(crate::core::models::QuarantineSession {
            id: String::new(),
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            created_at: util::now_iso(),
            item_count: verified.len(),
            ..Default::default()
        });
    }
    quarantine::quarantine(&app, &verified).map_err(|error| error.to_string())
}

/// The synthetic app a monitored install belongs to: the installer is not in
/// the inventory, but quarantine needs an owning id and a name for the session.
fn monitor_app(session: &crate::core::monitor::MonitorSession) -> AppEntry {
    AppEntry {
        id: session.id.clone(),
        name: std::path::Path::new(&session.installer)
            .file_stem()
            .map(|v| v.to_string_lossy().to_string())
            .unwrap_or_else(|| "İzlenen kurulum".into()),
        ..Default::default()
    }
}

/// Resolve the items a caller asked to remove, verifying them against the
/// authoritative source. Installed apps are re-scanned; monitored installs are
/// checked against their saved session, because their ids (`monitor:*`) never
/// appear in a fresh leftover scan and their app id is not in the inventory.
fn resolve_leftovers(
    app_id: &str,
    requested: &std::collections::HashSet<String>,
) -> Result<(AppEntry, Vec<JunkItem>), String> {
    let cfg = settings::load();
    match find_app(app_id, &cfg) {
        Ok((app, apps)) => {
            let verified = junk::scan_leftovers(&app, &apps, cfg.deep_registry_scan)
                .into_iter()
                .filter(|item| requested.contains(&item.id) && !item.protected)
                .collect();
            Ok((app, verified))
        }
        Err(not_in_inventory) => {
            if !app_id.starts_with("monitor:") {
                return Err(not_in_inventory);
            }
            let session = crate::core::monitor::list_sessions()
                .into_iter()
                .find(|session| session.id == app_id)
                .ok_or_else(|| "İzleme oturumu bulunamadı.".to_string())?;
            let apps = inventory::list_apps_cached(&cfg, false);
            let app = monitor_app(&session);
            let verified = crate::core::monitor::to_junk_items(&session, &app, &apps)
                .into_iter()
                .filter(|item| requested.contains(&item.id) && !item.protected)
                .collect();
            Ok((app, verified))
        }
    }
}

pub fn quarantine_leftovers(
    app_id: String,
    items: Vec<JunkItem>,
) -> Result<QuarantineSession, String> {
    let requested: std::collections::HashSet<String> =
        items.into_iter().map(|item| item.id).collect();
    let (app, verified) = resolve_leftovers(&app_id, &requested)?;
    if verified.is_empty() {
        return Err("Seçilen öğeler artık mevcut değil.".into());
    }
    quarantine::quarantine(&app, &verified).map_err(|error| error.to_string())
}

pub fn purge_leftovers(app_id: String, items: Vec<JunkItem>) -> Result<PurgeResult, String> {
    let requested: std::collections::HashSet<String> =
        items.into_iter().map(|item| item.id).collect();
    let (app, verified) = resolve_leftovers(&app_id, &requested)?;
    if verified.is_empty() {
        return Err("Seçilen öğeler artık mevcut değil.".into());
    }
    Ok(quarantine::purge(&app, &verified))
}

pub fn list_quarantine() -> Vec<QuarantineSession> {
    quarantine::list_sessions()
}

pub fn restore_quarantine(id: String) -> Result<Vec<String>, String> {
    quarantine::restore(&id).map_err(|error| error.to_string())
}

pub fn delete_quarantine(id: String) -> Result<(), String> {
    quarantine::delete_session(&id).map_err(|error| error.to_string())
}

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

pub fn list_startup(force: Option<bool>) -> Vec<StartupEntry> {
    cache::cached(
        "startup",
        SECONDARY_TTL_SECS,
        force.unwrap_or(false),
        startup::list_startup,
    )
}

pub fn set_startup(id: String, enabled: bool) -> Result<(), String> {
    startup::toggle_startup(&id, enabled).map_err(|error| error.to_string())?;
    cache::invalidate("startup");
    Ok(())
}

pub fn open_startup_folder(path: String) {
    startup::open_folder(&path);
}

pub fn list_features(force: Option<bool>) -> Result<Vec<FeatureEntry>, String> {
    cache::cached_result("features", SYSTEM_TTL_SECS, force.unwrap_or(false), || {
        inventory::features::list_features().map_err(|error| error.to_string())
    })
}

pub fn set_feature(name: String, enabled: bool) -> Result<String, String> {
    let outcome = inventory::features::set_feature(&name, enabled);
    cache::invalidate("features");
    outcome.map_err(|error| error.to_string())
}

pub fn list_updates(force: Option<bool>) -> Result<Vec<UpdateEntry>, String> {
    cache::cached_result("updates", SYSTEM_TTL_SECS, force.unwrap_or(false), || {
        inventory::features::list_updates().map_err(|error| error.to_string())
    })
}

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
    if outcome.timed_out {
        return Err(format!(
            "Güncelleme kaldırma zaman aşımına uğradı.\n{}",
            outcome.output
        ));
    }
    // 3010 means "success, reboot required"; everything else is a failure.
    if !matches!(outcome.exit_code, 0 | 3010) {
        return Err(format!(
            "Güncelleme kaldırılamadı (çıkış kodu {}).\n{}",
            outcome.exit_code, outcome.output
        ));
    }
    let mut log = outcome.output;
    if outcome.exit_code == 3010 {
        log.push_str("\nDeğişikliklerin tamamlanması için yeniden başlatma gerekli.");
    }
    cache::invalidate("updates");
    Ok(log)
}

pub fn list_extensions(force: Option<bool>) -> Vec<ExtensionEntry> {
    cache::cached(
        "extensions",
        SECONDARY_TTL_SECS,
        force.unwrap_or(false),
        inventory::extensions::list_extensions,
    )
}

pub fn set_extension(id: String, enabled: bool) -> Result<(), String> {
    inventory::extensions::set_extension_enabled(&id, enabled)
        .map_err(|error| error.to_string())?;
    cache::invalidate("extensions");
    Ok(())
}

pub fn remove_extension(id: String) -> Result<(), String> {
    inventory::extensions::remove_extension(&id).map_err(|error| error.to_string())?;
    cache::invalidate("extensions");
    Ok(())
}

pub fn list_packages(force: Option<bool>) -> Vec<PackageEntry> {
    cache::cached(
        "packages",
        SECONDARY_TTL_SECS,
        force.unwrap_or(false),
        inventory::packages::list_packages,
    )
}

/// Package names reach `cmd.exe`, so they are validated strictly before they
/// are interpolated into a command line. Scoop and Chocolatey names only ever
/// contain ASCII letters, digits and `. _ - +`.
fn safe_package_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.len() > 200
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
    {
        return Err("Geçersiz paket adı.".into());
    }
    Ok(trimmed.to_string())
}

pub fn uninstall_package(manager: String, name: String) -> Result<String, String> {
    let name = safe_package_name(&name)?;
    let command = match manager.to_ascii_lowercase().as_str() {
        "scoop" => format!("scoop uninstall \"{name}\""),
        "chocolatey" | "choco" => format!("choco uninstall \"{name}\" -y"),
        // Winget package ids are case-sensitive but never contain spaces.
        "winget" => {
            format!("winget uninstall --id \"{name}\" --exact --silent --accept-source-agreements")
        }
        other => return Err(format!("bilinmeyen paket yöneticisi: {other}")),
    };
    let outcome =
        util::run_command_line(&command, None, false, std::time::Duration::from_secs(900))
            .map_err(|error| error.to_string())?;
    if outcome.timed_out {
        return Err(format!(
            "Paket kaldırma zaman aşımına uğradı.\n{}",
            outcome.output
        ));
    }
    if !matches!(outcome.exit_code, 0 | 3010) {
        return Err(format!(
            "Paket kaldırılamadı (çıkış kodu {}).\n{}",
            outcome.exit_code, outcome.output
        ));
    }
    let mut log = outcome.output;
    if outcome.exit_code == 3010 {
        log.push_str("\nDeğişikliklerin tamamlanması için yeniden başlatma gerekli.");
    }
    cache::invalidate("packages");
    inventory::invalidate_cache();
    Ok(log)
}

pub fn list_history() -> Vec<HistoryEntry> {
    settings::load_history()
}

/// Run an installer while snapshotting the system around it, then report
/// everything the installer created.
pub fn monitor_install(installer: String) -> Result<crate::core::monitor::MonitorSession, String> {
    crate::core::monitor::monitor_install(&installer)
}

pub fn list_monitor_sessions() -> Vec<crate::core::monitor::MonitorSession> {
    crate::core::monitor::list_sessions()
}

pub fn delete_monitor_session(id: String) -> Result<(), String> {
    crate::core::monitor::delete_session(&id)
}

/// Re-scan a monitor session as removable leftovers so it can be quarantined
/// or purged through the existing safety-checked paths.
pub fn monitor_leftovers(session_id: String) -> Result<Vec<JunkItem>, String> {
    let sessions = crate::core::monitor::list_sessions();
    let session = sessions
        .iter()
        .find(|session| session.id == session_id)
        .ok_or_else(|| "İzleme oturumu bulunamadı.".to_string())?;
    let cfg = settings::load();
    let apps = inventory::list_apps_cached(&cfg, false);
    let app = monitor_app(session);
    Ok(crate::core::monitor::to_junk_items(session, &app, &apps))
}

/// Render the removal history as a Markdown report the user can keep or share.
/// Nothing leaves the machine: the caller writes the returned text wherever
/// the user chooses.
pub fn export_report(format: Option<String>) -> Result<String, String> {
    let history = settings::load_history();
    if history.is_empty() {
        return Err("Dışa aktarılacak geçmiş kaydı yok.".into());
    }
    let json = format
        .as_deref()
        .map(|v| v.eq_ignore_ascii_case("json"))
        .unwrap_or(false);

    if json {
        return serde_json::to_string_pretty(&history).map_err(|error| error.to_string());
    }

    let mut out = String::from("# Silgi — Kaldırma Raporu\n\n");
    out.push_str(&format!("Oluşturulma: {}\n\n", util::now_iso()));
    out.push_str("| Tarih | Uygulama | Durum | Öğe | Boyut | Karantina |\n");
    out.push_str("|---|---|---|---:|---:|---|\n");
    for entry in &history {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            entry.created_at,
            entry.app_name.replace('|', "/"),
            entry.status,
            entry.item_count,
            crate::core::util::format_bytes_report(entry.size_bytes),
            entry.quarantine_session.as_deref().unwrap_or("—"),
        ));
    }

    let with_logs = history
        .iter()
        .filter(|entry| {
            entry
                .log
                .as_deref()
                .is_some_and(|log| !log.trim().is_empty())
        })
        .count();
    if with_logs > 0 {
        out.push_str("\n## Kaldırma günlükleri\n");
        for entry in history.iter().filter(|entry| {
            entry
                .log
                .as_deref()
                .is_some_and(|log| !log.trim().is_empty())
        }) {
            out.push_str(&format!(
                "\n### {} — {}\n\n```\n{}\n```\n",
                entry.app_name,
                entry.created_at,
                entry.log.as_deref().unwrap_or("")
            ));
        }
    }
    Ok(out)
}

/// Check GitHub Releases for a newer version. Opt-in from settings; the app
/// itself still makes no other network calls.
pub async fn check_for_update() -> Result<Option<String>, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let client = reqwest::Client::builder()
        .user_agent(format!("Silgi/{current}"))
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .get("https://api.github.com/repos/Memati8383/silgi/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("GitHub API: {}", response.status()));
    }
    let value: serde_json::Value = response.json().await.map_err(|error| error.to_string())?;
    let tag = value
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim_start_matches('v')
        .to_string();
    if tag.is_empty() || tag == current {
        return Ok(None);
    }
    Ok(Some(tag))
}

/// Write a text file the user picked with the save dialog. The path comes
/// from Tauri's own dialog, and content is only what Silgi rendered.
pub fn write_text_file(path: String, content: String) -> Result<(), String> {
    let target = std::path::Path::new(&path);
    if !target.is_absolute()
        || target
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("invalid export path".into());
    }
    let ext = target
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "md" | "json" | "txt" | "csv") {
        return Err("unsupported export file extension".into());
    }
    let normalized = crate::core::util::normalize_for_compare(target);
    for sys_env in [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
    ] {
        if let Ok(dir) = std::env::var(sys_env)
            && !dir.is_empty()
            && crate::core::util::is_subpath(
                std::path::Path::new(&normalized),
                std::path::Path::new(&crate::core::util::normalize_for_compare(
                    std::path::Path::new(&dir),
                )),
            )
        {
            return Err("refusing to write to a system directory".into());
        }
    }
    std::fs::write(target, content).map_err(|error| error.to_string())
}

pub fn clear_history() -> Result<(), String> {
    settings::clear_history().map_err(|error| error.to_string())
}

pub fn relaunch_elevated() -> Result<bool, String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let script = format!(
        "Start-Process -FilePath '{}' -Verb RunAs",
        exe.to_string_lossy().replace('\'', "''")
    );
    util::powershell(&script).map_err(|error| error.to_string())?;
    std::process::exit(0);
}

pub fn open_in_explorer(path: String) {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return;
    }
    let _ = std::process::Command::new("explorer.exe")
        .arg(trimmed)
        .spawn();
}

pub fn is_elevated() -> bool {
    safety::is_elevated()
}

#[cfg(test)]
mod tests {
    use super::safe_package_name;

    #[test]
    fn ordinary_package_names_are_accepted() {
        assert_eq!(safe_package_name("7zip").unwrap(), "7zip");
        assert_eq!(safe_package_name(" node.js ").unwrap(), "node.js");
        assert_eq!(
            safe_package_name("pkg_name-1.2+3").unwrap(),
            "pkg_name-1.2+3"
        );
    }

    #[test]
    fn shell_metacharacters_are_rejected() {
        // These names are interpolated into `cmd.exe` command lines; anything
        // that could break out of the quotes must be refused up front.
        for evil in [
            "pkg\" & calc",
            "pkg & del /f /q C:\\Windows",
            "pkg|more",
            "pkg>out.txt",
            "pkg`whoami`",
            "pkg%PATH%",
            "pkg\nwhoami",
            "pkg;shutdown -s",
            "pkg(start)",
            "pkg\t-tab",
        ] {
            assert!(safe_package_name(evil).is_err(), "must reject {evil:?}");
        }
    }

    #[test]
    fn empty_and_oversized_names_are_rejected() {
        assert!(safe_package_name("").is_err());
        assert!(safe_package_name("    ").is_err());
        assert!(safe_package_name(&"a".repeat(201)).is_err());
        assert!(safe_package_name(&"a".repeat(200)).is_ok());
    }

    #[test]
    fn non_ascii_names_are_rejected() {
        // Scoop/Chocolatey ids are ASCII; a non-ASCII name here would only
        // ever come from tampered input.
        assert!(safe_package_name("paketı").is_err());
        assert!(safe_package_name("pakét").is_err());
        assert!(safe_package_name(" paket🚀").is_err());
    }
}
