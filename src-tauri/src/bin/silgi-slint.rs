#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use silgi_lib::core::{
    commands, i18n, inventory, models, monitor, quarantine, safety, settings, startup, theme,
    updater, util, watcher,
};
use slint::{ModelRc, SharedString, VecModel};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

slint::include_modules!();

/// Serializes (and orders) the background settings writes. Without this, two
/// quick toggles could spawn two threads whose writes land in reverse order,
/// leaving the older value on disk.
static SETTINGS_SAVE_LOCK: Mutex<()> = Mutex::new(());
static SETTINGS_SAVE_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Active UI language (`tr` or `en`). Kept in a static because worker threads
/// build localized status lines after the settings file has been written.
static LANGUAGE: Mutex<String> = Mutex::new(String::new());
/// Update found by the last check, waiting for the user to install it.
static PENDING_UPDATE: Mutex<Option<updater::UpdateInfo>> = Mutex::new(None);

#[derive(Default)]
struct AppState {
    tab: i32,
    app_filter: i32,
    request_id: u64,
    query: String,
    all_apps: Vec<models::AppEntry>,
    all_rows: Vec<UiRow>,
    leftover_apps: std::collections::HashMap<String, models::AppEntry>,
    leftover_items: std::collections::HashMap<String, models::JunkItem>,
    /// Application ids ticked for the batch uninstall bar.
    selected: BTreeSet<String>,
}

fn current_lang() -> String {
    LANGUAGE
        .lock()
        .map(|lang| lang.clone())
        .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
}

fn tr(source: &str) -> String {
    i18n::t(&current_lang(), source)
}

fn trf(source: &str, args: &[&str]) -> String {
    i18n::tf(&current_lang(), source, args)
}

/// Switch the bundled Slint catalog and the backend catalog together.
fn apply_language(code: &str) {
    let normalized = i18n::normalize(code);
    if let Ok(mut lang) = LANGUAGE.lock() {
        *lang = normalized.to_string();
    }
    // The Slint `@tr` bindings re-evaluate automatically once a catalog is
    // selected; backend text reads `LANGUAGE` on its next refresh. The
    // compiler emits the source (Turkish) strings at index 0, which the
    // runtime addresses with the empty language code.
    let catalog = if normalized == "tr" { "" } else { normalized };
    let _ = slint::select_bundled_translation(catalog);
}

fn apply_settings(ui: &AppWindow, cfg: &models::Settings) {
    ui.set_cfg_quarantine_days(cfg.quarantine_days as i32);
    ui.set_cfg_restore_point(cfg.create_restore_point);
    ui.set_cfg_quarantine_leftovers(cfg.quarantine_leftovers);
    ui.set_cfg_language(SharedString::from(i18n::normalize(&cfg.language)));
    ui.set_cfg_auto_scan_leftovers(cfg.scan_leftovers);
    ui.set_cfg_deep_registry_scan(cfg.deep_registry_scan);
    ui.set_cfg_confirm_before_delete(cfg.confirm_before_delete);
    ui.set_cfg_close_running_apps(cfg.close_running_apps);
    ui.set_cfg_show_system_apps(cfg.show_system_apps);
    ui.set_cfg_compact_list(cfg.compact_list);
    ui.set_cfg_auto_refresh(cfg.auto_refresh);
    ui.set_cfg_theme(SharedString::from(cfg.theme.as_str()));
    ui.set_cfg_auto_update(cfg.auto_update);
    ui.set_cfg_real_time_monitor(cfg.real_time_monitor);
    ui.global::<Theme>().set_dark(theme::resolve(&cfg.theme));
    ui.set_watch_active(cfg.real_time_monitor);
    ui.set_watch_count(watcher::recent(60).len() as i32);
    apply_language(&cfg.language);
}

fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".into();
    }
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.0} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn source_label(source: &models::AppSource) -> String {
    let source = match source {
        models::AppSource::Registry64 => "Masaüstü (64-bit)",
        models::AppSource::Registry32 => "Masaüstü (32-bit)",
        models::AppSource::RegistryUser => "Kullanıcı",
        models::AppSource::Store => "Microsoft Store",
        models::AppSource::Steam => "Steam",
        models::AppSource::Portable => "Taşınabilir",
        models::AppSource::Scoop => "Scoop",
        models::AppSource::Chocolatey => "Chocolatey",
        models::AppSource::Winget => "Winget",
        _ => "Masaüstü",
    };
    tr(source)
}

fn app_matches_filter(app: &models::AppEntry, filter: i32) -> bool {
    match filter {
        1 => matches!(
            app.source,
            models::AppSource::Registry64
                | models::AppSource::Registry32
                | models::AppSource::RegistryUser
        ),
        2 => matches!(app.source, models::AppSource::Store),
        3 => matches!(app.source, models::AppSource::Steam),
        4 => matches!(
            app.source,
            models::AppSource::Scoop | models::AppSource::Chocolatey | models::AppSource::Winget
        ),
        5 => matches!(app.source, models::AppSource::Portable),
        _ => true,
    }
}

fn apps_to_rows(apps: &[models::AppEntry], filter: i32) -> Vec<UiRow> {
    apps.iter()
        .filter(|app| app_matches_filter(app, filter))
        .map(|app| {
            let mut sub_parts = Vec::new();
            if let Some(p) = &app.publisher
                && !p.is_empty()
            {
                sub_parts.push(p.clone());
            }
            if let Some(v) = &app.version
                && !v.is_empty()
            {
                sub_parts.push(v.clone());
            }
            if let Some(loc) = &app.install_location
                && !loc.is_empty()
            {
                sub_parts.push(loc.clone());
            }
            let folder = app.install_location.clone().unwrap_or_default();
            UiRow {
                id: SharedString::from(app.id.clone()),
                title: SharedString::from(app.name.clone()),
                subtitle: SharedString::from(sub_parts.join(" · ")),
                badge: SharedString::from(source_label(&app.source)),
                size_text: SharedString::from(
                    app.size_bytes
                        .map(format_bytes)
                        .unwrap_or_else(|| "—".into()),
                ),
                date_text: SharedString::from(
                    app.install_date.clone().unwrap_or_else(|| "—".into()),
                ),
                is_protected: app.is_protected,
                enabled: true,
                has_toggle: false,
                has_folder: !folder.is_empty(),
                folder_path: SharedString::from(folder),
                has_remove: !app.is_protected,
                remove_label: SharedString::from(tr("Kaldır")),
                selectable: !app.is_protected,
                selected: false,
            }
        })
        .collect()
}

fn history_status_label(status: &str) -> String {
    let source = match status {
        "success" => "Başarılı",
        "partial" => "Kısmi",
        "failed" => "Başarısız",
        "no_uninstaller" => "Kaldırıcı yok",
        _ => "Bilinmiyor",
    };
    tr(source)
}

/// `2026-12-12T06:00:00+03:00` → `2026-12-12 06:00`, which fits the date
/// column instead of being clipped after the hour.
fn short_timestamp(value: &str) -> String {
    let trimmed = value.trim();
    if let Some((date, rest)) = trimmed.split_once('T') {
        let time: String = rest.chars().take(5).collect();
        return format!("{date} {time}");
    }
    trimmed.to_string()
}

fn fold(value: &str) -> String {
    value
        .chars()
        .flat_map(|c| c.to_lowercase())
        .filter(|c| *c != '\u{307}')
        .map(|c| match c {
            'ı' => 'i',
            _ => c,
        })
        .collect()
}

fn filter_rows(all: &[UiRow], query: &str) -> ModelRc<UiRow> {
    let q = fold(query.trim());
    let filtered: Vec<UiRow> = if q.is_empty() {
        all.to_vec()
    } else {
        all.iter()
            .filter(|r| {
                fold(&r.title).contains(&q)
                    || fold(&r.subtitle).contains(&q)
                    || fold(&r.badge).contains(&q)
            })
            .cloned()
            .collect()
    };
    ModelRc::new(VecModel::from(filtered))
}

fn tab_header(tab: i32) -> (String, String) {
    let (title, subtitle) = match tab {
        0 => (
            "Anasayfa",
            "Sistem özeti, uygulama dağılımı ve hızlı işlemler.",
        ),
        1 => (
            "Uygulamalar",
            "Kurulu programları inceleyin, kaldırın ve geride kalanları temizleyin.",
        ),
        2 => (
            "Kalıntılar",
            "Önceki kaldırmalardan kalan dosya ve kayıt defteri artıkları.",
        ),
        3 => (
            "İzleyici",
            "Kurulum izleme oturumları ve canlı sistem değişiklikleri.",
        ),
        4 => (
            "Başlangıç",
            "Windows açılışında otomatik başlayan programlar ve görevler.",
        ),
        5 => (
            "Windows özellikleri",
            "İsteğe bağlı Windows bileşenlerini açın veya kapatın.",
        ),
        6 => (
            "Güncellemeler",
            "Yüklü Windows güvenlik ve sistem güncellemeleri.",
        ),
        7 => (
            "Tarayıcı uzantıları",
            "Chrome, Edge, Brave ve Firefox uzantılarını yönetin.",
        ),
        8 => (
            "Paket yöneticileri",
            "Winget, Scoop ve Chocolatey paketlerini görüntüleyin ve kaldırın.",
        ),
        9 => (
            "Karantina",
            "Kaldırılan dosyaların yedekleri; gerekirse geri yükleyin.",
        ),
        10 => ("Geçmiş", "Tamamlanan kaldırma ve temizlik işlemleri."),
        11 => ("Ayarlar", "Silgi uygulama tercihleri ve güvenlik ayarları."),
        12 => ("Hakkında", "Uygulama bilgileri, sürüm ve teknik detaylar."),
        _ => ("Silgi", ""),
    };
    (tr(title), tr(subtitle))
}

struct DashboardData {
    apps: Vec<models::AppEntry>,
    startup_enabled: usize,
    startup_total: usize,
    extensions_count: usize,
    quarantine_count: usize,
    history: Vec<models::HistoryEntry>,
}

enum TabLoad {
    Dashboard(DashboardData),
    Apps(Vec<models::AppEntry>),
    Rows(Vec<UiRow>),
    Leftovers(Vec<(models::AppEntry, models::JunkItem)>),
}

fn junk_label(kind: models::JunkKind) -> String {
    let source = match kind {
        models::JunkKind::File => "Dosya",
        models::JunkKind::Dir => "Klasör",
        models::JunkKind::Shortcut => "Kısayol",
        models::JunkKind::RegKey => "Kayıt anahtarı",
        models::JunkKind::RegValue => "Kayıt değeri",
        models::JunkKind::Service => "Servis",
        models::JunkKind::Task => "Görev",
        models::JunkKind::Prefetch => "Prefetch",
        models::JunkKind::FirewallRule => "Güvenlik duvarı",
    };
    tr(source)
}

/// Leftovers for applications that were uninstalled earlier. History keeps the
/// app name and publisher, which is exactly what the leftover scanner needs;
/// the same protected-path checks run before anything can be quarantined.
fn scan_history_leftovers() -> Vec<(models::AppEntry, models::JunkItem)> {
    let apps = commands::list_apps(Some(false));
    let cfg = settings::load();
    let mut seen_apps = std::collections::HashSet::new();
    let mut seen_items = std::collections::HashSet::new();
    let mut result = Vec::new();
    for entry in settings::load_history().into_iter().take(25) {
        let key = fold(&format!(
            "{}|{}",
            entry.app_name,
            entry.publisher.clone().unwrap_or_default()
        ));
        if !seen_apps.insert(key) {
            continue;
        }
        let app = models::AppEntry {
            id: entry.app_id.clone(),
            name: entry.app_name.clone(),
            publisher: entry.publisher.clone(),
            ..Default::default()
        };
        for item in silgi_lib::core::junk::scan_leftovers(&app, &apps, cfg.deep_registry_scan) {
            if item.protected || !seen_items.insert(item.path.to_ascii_lowercase()) {
                continue;
            }
            result.push((app.clone(), item));
            if result.len() >= 400 {
                return result;
            }
        }
    }
    result
}

/// Rows for the live monitor tab: recent watcher events followed by recorded
/// installer sessions. Used by both the tab loader and the timer-driven poll so
/// the two can never disagree about what the tab shows.
fn monitor_rows() -> Vec<UiRow> {
    let mut rows: Vec<UiRow> = watcher::recent(60)
        .into_iter()
        .map(|event| {
            let badge = match event.kind {
                watcher::WatchKind::Installed => "Yeni yüklendi",
                watcher::WatchKind::Removed => "Kaldırıldı",
                watcher::WatchKind::Folder => "Yeni klasör",
            };
            let is_folder = event.source == "folder";
            UiRow {
                id: SharedString::from(event.id),
                title: SharedString::from(event.name),
                subtitle: SharedString::from(event.path.clone()),
                badge: SharedString::from(tr(badge)),
                size_text: SharedString::default(),
                date_text: SharedString::from(short_timestamp(&event.at)),
                is_protected: false,
                enabled: true,
                has_toggle: false,
                has_folder: is_folder,
                folder_path: SharedString::from(if is_folder { event.path } else { String::new() }),
                has_remove: false,
                remove_label: SharedString::default(),
                selectable: false,
                selected: false,
            }
        })
        .collect();
    for session in monitor::list_sessions() {
        rows.push(UiRow {
            id: SharedString::from(session.id),
            title: SharedString::from(session.installer),
            subtitle: SharedString::from(trf("{} değişiklik", &[&session.items.len().to_string()])),
            badge: SharedString::from(trf(
                "Çıkış: {}",
                &[&session.exit_code.unwrap_or(0).to_string()],
            )),
            size_text: SharedString::default(),
            date_text: SharedString::from(short_timestamp(&session.created_at)),
            is_protected: false,
            enabled: true,
            has_toggle: false,
            has_folder: false,
            folder_path: SharedString::default(),
            has_remove: false,
            remove_label: SharedString::default(),
            selectable: false,
            selected: false,
        });
    }
    rows
}

fn load_tab(tab: i32) -> Result<TabLoad, String> {
    match tab {
        0 => {
            let apps = commands::list_apps(Some(false));
            let startups = startup::list_startup();
            let startup_enabled = startups.iter().filter(|s| s.enabled).count();
            let startup_total = startups.len();
            let extensions_count = inventory::extensions::list_extensions().len();
            let quarantine_count = quarantine::list_sessions().len();
            let history = settings::load_history();
            Ok(TabLoad::Dashboard(DashboardData {
                apps,
                startup_enabled,
                startup_total,
                extensions_count,
                quarantine_count,
                history,
            }))
        }
        1 => Ok(TabLoad::Apps(commands::list_apps(Some(false)))),
        2 => Ok(TabLoad::Leftovers(scan_history_leftovers())),
        3 => Ok(TabLoad::Rows(monitor_rows())),
        4 => {
            let entries = startup::list_startup();
            Ok(TabLoad::Rows(
                entries
                    .into_iter()
                    .map(|e| UiRow {
                        id: SharedString::from(e.id),
                        title: SharedString::from(e.name),
                        subtitle: SharedString::from(e.command),
                        badge: SharedString::from(e.location),
                        size_text: SharedString::default(),
                        date_text: SharedString::default(),
                        is_protected: false,
                        enabled: e.enabled,
                        has_toggle: e.can_toggle,
                        has_folder: false,
                        folder_path: SharedString::default(),
                        has_remove: false,
                        remove_label: SharedString::default(),
                        selectable: false,
                        selected: false,
                    })
                    .collect(),
            ))
        }
        5 => {
            let features = inventory::features::list_features().map_err(|e| e.to_string())?;
            Ok(TabLoad::Rows(
                features
                    .into_iter()
                    .map(|f| UiRow {
                        id: SharedString::from(f.name),
                        title: SharedString::from(f.display_name),
                        subtitle: SharedString::from(f.description.unwrap_or(f.state)),
                        badge: SharedString::from("Windows"),
                        size_text: SharedString::default(),
                        date_text: SharedString::default(),
                        is_protected: false,
                        enabled: f.enabled,
                        has_toggle: true,
                        has_folder: false,
                        folder_path: SharedString::default(),
                        has_remove: false,
                        remove_label: SharedString::default(),
                        selectable: false,
                        selected: false,
                    })
                    .collect(),
            ))
        }
        6 => {
            let updates = inventory::features::list_updates().map_err(|e| e.to_string())?;
            Ok(TabLoad::Rows(
                updates
                    .into_iter()
                    .map(|u| UiRow {
                        id: SharedString::from(u.kb.clone()),
                        title: SharedString::from(u.kb),
                        subtitle: SharedString::from(u.description.unwrap_or_default()),
                        badge: SharedString::from("KB"),
                        size_text: SharedString::default(),
                        date_text: SharedString::from(u.installed_on.unwrap_or_default()),
                        is_protected: false,
                        enabled: true,
                        has_toggle: false,
                        has_folder: false,
                        folder_path: SharedString::default(),
                        has_remove: u.removable,
                        remove_label: SharedString::from(tr("Kaldır")),
                        selectable: false,
                        selected: false,
                    })
                    .collect(),
            ))
        }
        7 => {
            let exts = inventory::extensions::list_extensions();
            Ok(TabLoad::Rows(
                exts.into_iter()
                    .map(|ext| UiRow {
                        id: SharedString::from(ext.id),
                        title: SharedString::from(ext.name),
                        subtitle: SharedString::from(
                            ext.description.unwrap_or_else(|| ext.path.clone()),
                        ),
                        badge: SharedString::from(ext.browser),
                        size_text: SharedString::default(),
                        date_text: SharedString::from(ext.version.unwrap_or_default()),
                        is_protected: false,
                        enabled: ext.enabled,
                        has_toggle: true,
                        has_folder: true,
                        folder_path: SharedString::from(ext.path),
                        has_remove: true,
                        remove_label: SharedString::from(tr("Sil")),
                        selectable: false,
                        selected: false,
                    })
                    .collect(),
            ))
        }
        8 => {
            let pkgs = inventory::packages::list_packages();
            Ok(TabLoad::Rows(
                pkgs.into_iter()
                    .map(|pkg| {
                        let folder = pkg.install_path.clone().unwrap_or_default();
                        UiRow {
                            id: SharedString::from(format!("{}|{}", pkg.manager, pkg.name)),
                            title: SharedString::from(pkg.name),
                            subtitle: SharedString::from(folder.clone()),
                            badge: SharedString::from(pkg.manager),
                            size_text: SharedString::default(),
                            date_text: SharedString::from(pkg.version.unwrap_or_default()),
                            is_protected: false,
                            enabled: true,
                            has_toggle: false,
                            has_folder: !folder.is_empty(),
                            folder_path: SharedString::from(folder),
                            has_remove: true,
                            remove_label: SharedString::from(tr("Kaldır")),
                            selectable: false,
                            selected: false,
                        }
                    })
                    .collect(),
            ))
        }
        9 => {
            let sessions = quarantine::list_sessions();
            Ok(TabLoad::Rows(
                sessions
                    .into_iter()
                    .map(|s| UiRow {
                        id: SharedString::from(s.id),
                        title: SharedString::from(s.app_name),
                        subtitle: SharedString::from(trf("{} öğe", &[&s.items.len().to_string()])),
                        badge: SharedString::from(if s.restored {
                            tr("Geri yüklendi")
                        } else {
                            tr("Karantina")
                        }),
                        size_text: SharedString::default(),
                        date_text: SharedString::from(s.created_at),
                        is_protected: false,
                        enabled: true,
                        has_toggle: false,
                        has_folder: false,
                        folder_path: SharedString::default(),
                        has_remove: !s.restored,
                        remove_label: SharedString::from(tr("Geri Yükle")),
                        selectable: false,
                        selected: false,
                    })
                    .collect(),
            ))
        }
        10 => {
            let history = settings::load_history();
            Ok(TabLoad::Rows(
                history
                    .into_iter()
                    .map(|h| UiRow {
                        id: SharedString::from(h.id),
                        title: SharedString::from(h.app_name),
                        subtitle: SharedString::from(trf("{} öğe", &[&h.item_count.to_string()])),
                        badge: SharedString::from(history_status_label(&h.status)),
                        size_text: SharedString::from(format_bytes(h.size_bytes)),
                        date_text: SharedString::from(short_timestamp(&h.created_at)),
                        is_protected: false,
                        enabled: true,
                        has_toggle: false,
                        has_folder: false,
                        folder_path: SharedString::default(),
                        has_remove: false,
                        remove_label: SharedString::default(),
                        selectable: false,
                        selected: false,
                    })
                    .collect(),
            ))
        }
        11 => {
            let cfg = settings::load();
            Ok(TabLoad::Rows(vec![UiRow {
                id: SharedString::from(cfg.language),
                title: SharedString::from(cfg.quarantine_days.to_string()),
                subtitle: SharedString::default(),
                badge: SharedString::default(),
                size_text: SharedString::default(),
                date_text: SharedString::default(),
                is_protected: cfg.create_restore_point,
                enabled: cfg.scan_leftovers,
                has_toggle: false,
                has_folder: false,
                folder_path: SharedString::default(),
                has_remove: false,
                remove_label: SharedString::default(),
                selectable: false,
                selected: false,
            }]))
        }
        _ => Ok(TabLoad::Rows(Vec::new())),
    }
}

fn spawn_load(ui_weak: slint::Weak<AppWindow>, state: Arc<Mutex<AppState>>, tab: i32) {
    let req_id = {
        let mut st = state.lock().unwrap();
        st.tab = tab;
        st.request_id += 1;
        st.all_rows.clear();
        st.request_id
    };
    let (title, subtitle) = tab_header(tab);
    if let Some(ui) = ui_weak.upgrade() {
        ui.set_page_title(SharedString::from(title));
        ui.set_page_subtitle(SharedString::from(subtitle));
        ui.set_is_loading(true);
        ui.set_rows(ModelRc::new(VecModel::from(Vec::new())));
        ui.set_status_text(SharedString::from(tr("Yükleniyor...")));
    }
    std::thread::spawn(move || {
        let result = load_tab(tab);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut st = state.lock().unwrap();
                if st.request_id != req_id {
                    return;
                }
                ui.set_is_loading(false);
                match result {
                    Ok(TabLoad::Dashboard(d)) => {
                        let total = d.apps.len();
                        let total_size: u64 = d.apps.iter().filter_map(|a| a.size_bytes).sum();
                        let desktop_count =
                            d.apps.iter().filter(|a| app_matches_filter(a, 1)).count();
                        let store_count =
                            d.apps.iter().filter(|a| app_matches_filter(a, 2)).count();
                        let game_count = d.apps.iter().filter(|a| app_matches_filter(a, 3)).count();
                        let pkg_count = d.apps.iter().filter(|a| app_matches_filter(a, 4)).count();
                        let portable_count =
                            d.apps.iter().filter(|a| app_matches_filter(a, 5)).count();

                        ui.set_stat_total_apps(SharedString::from(total.to_string()));
                        ui.set_stat_total_size(SharedString::from(format_bytes(total_size)));
                        ui.set_stat_desktop_apps(SharedString::from(desktop_count.to_string()));
                        ui.set_stat_store_apps(SharedString::from(store_count.to_string()));
                        ui.set_stat_game_apps(SharedString::from(game_count.to_string()));
                        ui.set_stat_pkg_apps(SharedString::from(pkg_count.to_string()));
                        ui.set_stat_portable_apps(SharedString::from(portable_count.to_string()));
                        let denom = total.max(1) as f32;
                        ui.set_ratio_desktop(desktop_count as f32 / denom);
                        ui.set_ratio_store(store_count as f32 / denom);
                        ui.set_ratio_pkg(pkg_count as f32 / denom);
                        ui.set_ratio_game(game_count as f32 / denom);
                        ui.set_ratio_portable(portable_count as f32 / denom);
                        ui.set_stat_startup(SharedString::from(format!(
                            "{} / {}",
                            d.startup_enabled, d.startup_total
                        )));
                        ui.set_stat_extensions(SharedString::from(d.extensions_count.to_string()));
                        ui.set_stat_quarantine(SharedString::from(d.quarantine_count.to_string()));
                        ui.set_stat_history(SharedString::from(d.history.len().to_string()));

                        let mut sized: Vec<&models::AppEntry> = d
                            .apps
                            .iter()
                            .filter(|a| a.size_bytes.unwrap_or(0) > 0)
                            .collect();
                        sized.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
                        let top: Vec<TopApp> = sized
                            .into_iter()
                            .take(5)
                            .map(|a| TopApp {
                                name: SharedString::from(a.name.clone()),
                                size_text: SharedString::from(format_bytes(
                                    a.size_bytes.unwrap_or(0),
                                )),
                            })
                            .collect();
                        ui.set_top_apps(ModelRc::new(VecModel::from(top)));

                        let recent_rows: Vec<UiRow> = d
                            .history
                            .into_iter()
                            .take(10)
                            .map(|h| UiRow {
                                id: SharedString::from(h.id),
                                title: SharedString::from(h.app_name),
                                subtitle: SharedString::from(trf(
                                    "{} öğe",
                                    &[&h.item_count.to_string()],
                                )),
                                badge: SharedString::from(history_status_label(&h.status)),
                                size_text: SharedString::from(format_bytes(h.size_bytes)),
                                date_text: SharedString::from(short_timestamp(&h.created_at)),
                                is_protected: false,
                                enabled: true,
                                has_toggle: false,
                                has_folder: false,
                                folder_path: SharedString::default(),
                                has_remove: false,
                                remove_label: SharedString::default(),
                                selectable: false,
                                selected: false,
                            })
                            .collect();
                        st.all_apps = d.apps;
                        st.all_rows = recent_rows;
                        ui.set_rows(filter_rows(&st.all_rows, &st.query));
                        ui.set_status_text(SharedString::from(tr("Sistem özeti güncellendi.")));
                    }
                    Ok(TabLoad::Apps(apps)) => {
                        let total = apps.len();
                        let total_size: u64 = apps.iter().filter_map(|a| a.size_bytes).sum();
                        let store_count = apps
                            .iter()
                            .filter(|a| matches!(a.source, models::AppSource::Store))
                            .count();
                        let portable_count = apps
                            .iter()
                            .filter(|a| matches!(a.source, models::AppSource::Portable))
                            .count();

                        ui.set_stat_total_apps(SharedString::from(total.to_string()));
                        ui.set_stat_total_size(SharedString::from(format_bytes(total_size)));
                        ui.set_stat_store_apps(SharedString::from(store_count.to_string()));
                        ui.set_stat_portable_apps(SharedString::from(portable_count.to_string()));

                        let filter = st.app_filter;
                        st.all_apps = apps;
                        st.all_rows = apps_to_rows(&st.all_apps, filter);
                        ui.set_rows(filter_rows(&st.all_rows, &st.query));
                        ui.set_status_text(SharedString::from(trf(
                            "{} uygulama listelendi.",
                            &[&total.to_string()],
                        )));
                    }
                    Ok(TabLoad::Rows(rows)) => {
                        if tab == 12 {
                            ui.set_status_text(SharedString::from(trf(
                                "Silgi v{}",
                                &[env!("CARGO_PKG_VERSION")],
                            )));
                        } else if tab == 11 {
                            let cfg = settings::load();
                            apply_settings(&ui, &cfg);
                            ui.set_status_text(SharedString::from(tr("Ayarlar yüklendi.")));
                        } else {
                            let count = rows.len();
                            st.all_rows = rows;
                            ui.set_rows(filter_rows(&st.all_rows, &st.query));
                            ui.set_status_text(SharedString::from(trf(
                                "{} öğe listelendi.",
                                &[&count.to_string()],
                            )));
                        }
                    }
                    Ok(TabLoad::Leftovers(pairs)) => {
                        let mut owners = std::collections::HashMap::new();
                        let mut items_map = std::collections::HashMap::new();
                        let mut rows = Vec::new();
                        for (app, item) in pairs {
                            owners.insert(item.id.clone(), app);
                            let row = UiRow {
                                id: SharedString::from(item.id.clone()),
                                title: SharedString::from(item.display_name.clone()),
                                subtitle: SharedString::from(item.path.clone()),
                                badge: SharedString::from(junk_label(item.kind)),
                                size_text: SharedString::from(
                                    item.size_bytes.map(format_bytes).unwrap_or_default(),
                                ),
                                date_text: SharedString::default(),
                                is_protected: item.protected,
                                enabled: true,
                                has_toggle: false,
                                has_folder: true,
                                folder_path: SharedString::from(item.path.clone()),
                                has_remove: !item.protected,
                                remove_label: SharedString::from(tr("Karantinaya Al")),
                                selectable: false,
                                selected: false,
                            };
                            items_map.insert(item.id.clone(), item);
                            rows.push(row);
                        }
                        st.leftover_apps = owners;
                        st.leftover_items = items_map;
                        let count = rows.len();
                        st.all_rows = rows;
                        ui.set_rows(filter_rows(&st.all_rows, &st.query));
                        ui.set_status_text(SharedString::from(trf(
                            "{} kalıntı bulundu. Seçtikleriniz karantinaya alınır.",
                            &[&count.to_string()],
                        )));
                    }
                    Err(err) => {
                        ui.set_status_text(SharedString::from(trf(
                            "Hata: {}",
                            &[&err.to_string()],
                        )));
                    }
                }
            }
        });
    });
}

fn maybe_check_updates(ui_weak: slint::Weak<AppWindow>, enabled: bool) {
    if !enabled || std::env::var_os("SILGI_NO_UPDATE_CHECK").is_some() {
        return;
    }
    std::thread::spawn(move || {
        let result = updater::check();
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            // Startup checks stay silent unless there is something to offer.
            if let Ok(Some(info)) = result {
                ui.set_update_available(true);
                ui.set_update_version(SharedString::from(info.version.clone()));
                ui.set_update_status(SharedString::from(trf("Yeni sürüm: v{}", &[&info.version])));
                if let Ok(mut pending) = PENDING_UPDATE.lock() {
                    *pending = Some(info);
                }
            }
        });
    });
}

fn register_new_callbacks(ui: &AppWindow, state: Arc<Mutex<AppState>>) {
    // ---------------------------------------------------------- selection
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_toggle_select(move |id| {
            let id = id.to_string();
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut st = state.lock().unwrap();
            if !st.selected.remove(&id) {
                st.selected.insert(id.clone());
            }
            let selected = st.selected.contains(&id);
            if let Some(row) = st
                .all_rows
                .iter_mut()
                .find(|row| row.id.as_str() == id.as_str())
            {
                row.selected = selected;
            }
            ui.set_selected_count(st.selected.len() as i32);
            ui.set_rows(filter_rows(&st.all_rows, &st.query));
        });
    }

    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_select_all(move |all| {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut st = state.lock().unwrap();
            if all {
                let ids: Vec<String> = st
                    .all_rows
                    .iter()
                    .filter(|row| row.selectable)
                    .map(|row| row.id.to_string())
                    .collect();
                for row in &mut st.all_rows {
                    row.selected = row.selectable;
                }
                st.selected = ids.into_iter().collect();
            } else {
                for row in &mut st.all_rows {
                    row.selected = false;
                }
                st.selected.clear();
            }
            ui.set_selected_count(st.selected.len() as i32);
            ui.set_rows(filter_rows(&st.all_rows, &st.query));
        });
    }

    // ------------------------------------------------------- batch uninstall
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_batch_remove(move || {
            let targets: Vec<(String, String)> = {
                let mut st = state.lock().unwrap();
                let ids: Vec<String> = st.selected.iter().cloned().collect();
                st.selected.clear();
                for row in &mut st.all_rows {
                    row.selected = false;
                }
                if let Some(ui) = ui_weak.upgrade() {
                    ui.set_selected_count(0);
                    ui.set_rows(filter_rows(&st.all_rows, &st.query));
                }
                ids.iter()
                    .filter_map(|id| {
                        st.all_apps
                            .iter()
                            .find(|app| &app.id == id)
                            .map(|app| (id.clone(), app.name.clone()))
                    })
                    .collect()
            };
            if targets.is_empty() {
                return;
            }
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_status_text(SharedString::from(tr("İşlem yürütülüyor...")));
            }
            let ui_weak = ui_weak.clone();
            let state = state.clone();
            std::thread::spawn(move || {
                let cfg = settings::load();
                let options = models::UninstallOptions {
                    quiet: cfg.quiet_by_default,
                    create_restore_point: cfg.create_restore_point,
                    scan_leftovers: cfg.scan_leftovers,
                    remove_leftovers: cfg.scan_leftovers && cfg.quarantine_leftovers,
                    purge_leftovers: false,
                    deep_registry_scan: cfg.deep_registry_scan,
                };
                let total = targets.len();
                let mut succeeded = 0usize;
                let mut failed = 0usize;
                let mut removed: Vec<String> = Vec::new();
                for (index, (id, name)) in targets.iter().enumerate() {
                    let message = trf(
                        "{} / {} kaldırılıyor: {}",
                        &[&(index + 1).to_string(), &total.to_string(), name],
                    );
                    let ui_step = ui_weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_step.upgrade() {
                            ui.set_status_text(SharedString::from(message));
                        }
                    });
                    match commands::uninstall_app_sync(id.clone(), options.clone()) {
                        Ok(result) if matches!(result.status.as_str(), "success" | "partial") => {
                            succeeded += 1;
                            removed.push(id.clone());
                        }
                        _ => failed += 1,
                    }
                }
                let done = trf(
                    "Toplu kaldırma tamamlandı: {} başarılı, {} hatalı.",
                    &[&succeeded.to_string(), &failed.to_string()],
                );
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_weak.upgrade() {
                        let mut st = state.lock().unwrap();
                        st.all_apps.retain(|app| !removed.contains(&app.id));
                        st.all_rows
                            .retain(|row| !removed.iter().any(|id| id == row.id.as_str()));
                        ui.set_rows(filter_rows(&st.all_rows, &st.query));
                        ui.set_stat_total_apps(SharedString::from(st.all_apps.len().to_string()));
                        ui.set_status_text(SharedString::from(done));
                    }
                });
            });
        });
    }

    // ------------------------------------------------------------ updater
    {
        let ui_weak = ui.as_weak();
        ui.on_check_updates(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            ui.set_is_updating(true);
            ui.set_update_status(SharedString::from(tr("Güncelleme denetleniyor...")));
            let ui_weak = ui_weak.clone();
            std::thread::spawn(move || {
                let result = updater::check();
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = ui_weak.upgrade() else {
                        return;
                    };
                    ui.set_is_updating(false);
                    match result {
                        Ok(Some(info)) => {
                            ui.set_update_available(true);
                            ui.set_update_version(SharedString::from(info.version.clone()));
                            ui.set_update_status(SharedString::from(trf(
                                "Güncelleme bulundu: v{}",
                                &[&info.version],
                            )));
                            if let Ok(mut pending) = PENDING_UPDATE.lock() {
                                *pending = Some(info);
                            }
                        }
                        Ok(None) => {
                            ui.set_update_available(false);
                            ui.set_update_version(SharedString::default());
                            ui.set_update_status(SharedString::from(trf(
                                "En son sürümü kullanıyorsunuz (v{}).",
                                &[updater::current_version()],
                            )));
                        }
                        Err(error) => {
                            ui.set_update_status(SharedString::from(trf(
                                "Güncelleme denetlenemedi: {}",
                                &[&error],
                            )));
                        }
                    }
                });
            });
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_install_update(move || {
            let info = PENDING_UPDATE
                .lock()
                .ok()
                .and_then(|mut pending| pending.take());
            let Some(info) = info else {
                return;
            };
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            ui.set_is_updating(true);
            ui.set_update_status(SharedString::from(tr("Güncelleme indiriliyor...")));
            let ui_weak = ui_weak.clone();
            std::thread::spawn(move || {
                let result = updater::install(&info);
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = ui_weak.upgrade() else {
                        return;
                    };
                    ui.set_is_updating(false);
                    match result {
                        Ok(()) => {
                            ui.set_update_status(SharedString::from(tr(
                                "Güncelleme uygulandı. Silgi yeniden başlatılıyor...",
                            )));
                            // The helper waits for this PID before replacing the
                            // executable, so exiting is what completes the swap.
                            std::thread::spawn(|| {
                                std::thread::sleep(std::time::Duration::from_millis(800));
                                std::process::exit(0);
                            });
                        }
                        Err(error) => {
                            ui.set_update_status(SharedString::from(trf(
                                "Güncelleme uygulanamadı: {}",
                                &[&error],
                            )));
                        }
                    }
                });
            });
        });
    }

    // ------------------------------------------------------- live monitor
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_watch_poll(move || {
            let events = watcher::recent(60);
            let rows = monitor_rows();
            if let Some(ui) = ui_weak.upgrade() {
                let mut st = state.lock().unwrap();
                st.all_rows = rows;
                ui.set_rows(filter_rows(&st.all_rows, &st.query));
                ui.set_watch_active(watcher::is_enabled());
                ui.set_watch_count(events.len() as i32);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_clear_watch(move || {
            watcher::clear();
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_status_text(SharedString::from(tr("Canlı izleme temizlendi.")));
                ui.invoke_watch_poll();
            }
        });
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    let cfg = settings::load();
    apply_settings(&ui, &cfg);
    ui.set_is_elevated(safety::is_elevated());
    ui.set_is_admin(safety::is_elevated());
    ui.set_app_version(SharedString::from(env!("CARGO_PKG_VERSION")));
    ui.set_app_arch(SharedString::from(std::env::consts::ARCH));
    let state = Arc::new(Mutex::new(AppState::default()));

    watcher::start();
    watcher::set_enabled(cfg.real_time_monitor);

    spawn_load(ui.as_weak(), state.clone(), 0);
    maybe_check_updates(ui.as_weak(), cfg.auto_update);

    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_tab_changed(move |tab| {
            {
                let mut st = state.lock().unwrap();
                st.query.clear();
            }
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_search_query(SharedString::default());
                // Entering the monitor tab should show live events right away
                // instead of waiting for the next timer tick.
                if tab == 3 {
                    ui.invoke_watch_poll();
                }
            }
            spawn_load(ui_weak.clone(), state.clone(), tab);
        });
    }

    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_filter_changed(move |filter| {
            let mut st = state.lock().unwrap();
            st.app_filter = filter;
            if st.tab == 1 {
                st.all_rows = apps_to_rows(&st.all_apps, filter);
                let selected = st.selected.clone();
                for row in &mut st.all_rows {
                    row.selected = selected.contains(row.id.as_str());
                }
                if let Some(ui) = ui_weak.upgrade() {
                    ui.set_rows(filter_rows(&st.all_rows, &st.query));
                }
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_refresh_clicked(move || {
            let tab = state.lock().unwrap().tab;
            spawn_load(ui_weak.clone(), state.clone(), tab);
        });
    }

    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_search_changed(move |query| {
            let mut st = state.lock().unwrap();
            st.query = query.to_string();
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_rows(filter_rows(&st.all_rows, &st.query));
            }
        });
    }

    ui.on_open_folder(move |path| {
        commands::open_in_explorer(path.to_string());
    });

    ui.on_open_url(move |url| {
        let _ = util::open_url(url.as_str());
    });

    ui.on_relaunch_elevated(move || {
        let _ = commands::relaunch_elevated();
    });

    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_save_settings(move |next: AppSettings| {
            let ui_weak = ui_weak.clone();
            let state = state.clone();
            let previous_language = current_lang();
            let generation = SETTINGS_SAVE_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
            // Settings live on disk; never block the UI thread on the
            // inter-process lock while the user is clicking +/-. Only the
            // newest queued write is applied, so rapid toggles cannot be
            // persisted out of order.
            std::thread::spawn(move || {
                let res = {
                    let _guard = SETTINGS_SAVE_LOCK
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    if SETTINGS_SAVE_GENERATION.load(Ordering::SeqCst) != generation {
                        return;
                    }
                    let mut cfg = settings::load();
                    cfg.quarantine_days = next.days.clamp(1, 365) as u32;
                    cfg.create_restore_point = next.restore_point;
                    cfg.scan_leftovers = next.scan_leftovers;
                    cfg.quarantine_leftovers = next.quarantine_leftovers;
                    cfg.language = i18n::normalize(&next.language).to_string();
                    cfg.deep_registry_scan = next.deep_registry;
                    cfg.confirm_before_delete = next.confirm_delete;
                    cfg.close_running_apps = next.close_apps;
                    cfg.show_system_apps = next.show_system;
                    cfg.compact_list = next.compact;
                    cfg.auto_refresh = next.auto_refresh;
                    cfg.theme = next.theme.to_string();
                    cfg.auto_update = next.auto_update;
                    cfg.real_time_monitor = next.real_time_monitor;
                    settings::save(&cfg).map(|()| cfg)
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_weak.upgrade() {
                        match res {
                            Ok(cfg) => {
                                apply_settings(&ui, &cfg);
                                watcher::set_enabled(cfg.real_time_monitor);
                                if current_lang() != previous_language {
                                    // Labels assembled in Rust (rows, tab
                                    // headers, status line) keep the old
                                    // language until the tab is rebuilt.
                                    let tab = state.lock().unwrap().tab;
                                    spawn_load(ui.as_weak(), state.clone(), tab);
                                } else {
                                    ui.set_status_text(SharedString::from(tr(
                                        "Ayarlar kaydedildi.",
                                    )));
                                }
                            }
                            Err(e) => {
                                ui.set_status_text(SharedString::from(trf(
                                    "Hata: {}",
                                    &[&e.to_string()],
                                )));
                            }
                        }
                    }
                });
            });
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_clear_cache_clicked(move || {
            inventory::invalidate_cache();
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_status_text(SharedString::from(tr("Önbellek temizlendi.")));
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_clear_history_clicked(move || {
            let ui_weak = ui_weak.clone();
            std::thread::spawn(move || {
                let res = settings::clear_history();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_weak.upgrade() {
                        match res {
                            Ok(()) => {
                                ui.set_status_text(SharedString::from(tr("Geçmiş temizlendi.")))
                            }
                            Err(e) => ui.set_status_text(SharedString::from(trf(
                                "Hata: {}",
                                &[&e.to_string()],
                            ))),
                        }
                    }
                });
            });
        });
    }

    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_toggle_row(move |id, enabled| {
            let tab = state.lock().unwrap().tab;
            let id_str = id.to_string();
            let ui_weak = ui_weak.clone();
            let state_clone = state.clone();
            std::thread::spawn(move || {
                let res = match tab {
                    4 => commands::set_startup(id_str.clone(), enabled),
                    5 => commands::set_feature(id_str.clone(), enabled).map(|_| ()),
                    7 => commands::set_extension(id_str.clone(), enabled),
                    _ => Ok(()),
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_weak.upgrade() {
                        let mut st = state_clone.lock().unwrap();
                        match res {
                            Ok(()) => {
                                if let Some(row) =
                                    st.all_rows.iter_mut().find(|r| r.id.as_str() == id_str)
                                {
                                    row.enabled = enabled;
                                }
                                ui.set_rows(filter_rows(&st.all_rows, &st.query));
                                ui.set_status_text(SharedString::from(tr("Güncellendi.")));
                            }
                            Err(err) => {
                                ui.set_rows(filter_rows(&st.all_rows, &st.query));
                                ui.set_status_text(SharedString::from(trf(
                                    "Hata: {}",
                                    &[&err.to_string()],
                                )));
                            }
                        }
                    }
                });
            });
        });
    }

    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        ui.on_remove_row(move |id| {
            let tab = state.lock().unwrap().tab;
            let id_str = id.to_string();
            let install_location = {
                let st = state.lock().unwrap();
                st.all_apps
                    .iter()
                    .find(|app| app.id == id_str)
                    .and_then(|app| app.install_location.clone())
            };
            let ui_weak = ui_weak.clone();
            let state_clone = state.clone();
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_status_text(SharedString::from(tr("İşlem yürütülüyor...")));
            }
            std::thread::spawn(move || {
                let res: Result<String, String> = match tab {
                    1 => {
                        let cfg = settings::load();
                        if cfg.close_running_apps
                            && let Some(folder) = install_location.as_deref()
                        {
                            for process in silgi_lib::core::processes::processes_in_folder(folder) {
                                let _ = commands::close_app_process(process.pid);
                            }
                        }
                        let options = models::UninstallOptions {
                            quiet: cfg.quiet_by_default,
                            create_restore_point: cfg.create_restore_point,
                            scan_leftovers: cfg.scan_leftovers,
                            remove_leftovers: cfg.scan_leftovers && cfg.quarantine_leftovers,
                            purge_leftovers: false,
                            deep_registry_scan: cfg.deep_registry_scan,
                        };
                        match commands::uninstall_app_sync(id_str.clone(), options) {
                            Ok(result)
                                if matches!(result.status.as_str(), "success" | "partial") =>
                            {
                                Ok(result.message)
                            }
                            Ok(result) => Err(result.message),
                            Err(error) => Err(error),
                        }
                    }
                    2 => {
                        let (app, item) = {
                            let st = state_clone.lock().unwrap();
                            (
                                st.leftover_apps.get(&id_str).cloned(),
                                st.leftover_items.get(&id_str).cloned(),
                            )
                        };
                        match (app, item) {
                            (Some(app), Some(item)) => quarantine::quarantine(&app, &[item])
                                .map(|session| {
                                    trf(
                                        "{} öğe karantinaya alındı (oturum {}).",
                                        &[&session.item_count.to_string(), &session.id],
                                    )
                                })
                                .map_err(|e| e.to_string()),
                            _ => Err(tr("Kalıntı kaydı artık mevcut değil.")),
                        }
                    }
                    6 => commands::uninstall_update(id_str.clone())
                        .map(|_| trf("{} kaldırıldı.", &[&id_str])),
                    7 => commands::remove_extension(id_str.clone()).map(|_| tr("Uzantı silindi.")),
                    8 => {
                        if let Some((mgr, name)) = id_str.split_once(':') {
                            commands::uninstall_package(mgr.to_string(), name.to_string())
                                .map(|_| trf("{} kaldırıldı.", &[name]))
                        } else {
                            Err(tr("Geçersiz paket kimliği"))
                        }
                    }
                    9 => quarantine::restore(&id_str)
                        .map(|_| tr("Karantina geri yüklendi."))
                        .map_err(|e| e.to_string()),
                    _ => Err(tr("Bu sekme için desteklenmiyor.")),
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_weak.upgrade() {
                        match res {
                            Ok(msg) => {
                                let mut st = state_clone.lock().unwrap();
                                st.all_rows.retain(|r| r.id.as_str() != id_str);
                                if tab == 1 {
                                    st.all_apps.retain(|app| app.id != id_str);
                                }
                                st.leftover_apps.remove(&id_str);
                                st.leftover_items.remove(&id_str);
                                ui.set_rows(filter_rows(&st.all_rows, &st.query));
                                if tab == 1 {
                                    ui.set_stat_total_apps(SharedString::from(
                                        st.all_apps.len().to_string(),
                                    ));
                                }
                                ui.set_status_text(SharedString::from(msg));
                            }
                            Err(err) => {
                                ui.set_status_text(SharedString::from(trf(
                                    "Hata: {}",
                                    &[&err.to_string()],
                                )));
                            }
                        }
                    }
                });
            });
        });
    }

    register_new_callbacks(&ui, state.clone());
    ui.run()
}
