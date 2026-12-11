#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use silgi_lib::core::{
    commands, inventory, models, monitor, quarantine, safety, settings, startup, util,
};
use slint::{ModelRc, SharedString, VecModel};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

slint::include_modules!();

/// Serializes (and orders) the background settings writes. Without this, two
/// quick toggles could spawn two threads whose writes land in reverse order,
/// leaving the older value on disk.
static SETTINGS_SAVE_LOCK: Mutex<()> = Mutex::new(());
static SETTINGS_SAVE_GENERATION: AtomicU64 = AtomicU64::new(0);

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

fn source_label(source: &models::AppSource) -> &'static str {
    match source {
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
    }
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
                remove_label: SharedString::from("Kaldır"),
            }
        })
        .collect()
}

fn history_status_label(status: &str) -> &'static str {
    match status {
        "success" => "Başarılı",
        "partial" => "Kısmi",
        "failed" => "Başarısız",
        "no_uninstaller" => "Kaldırıcı yok",
        _ => "Bilinmiyor",
    }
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

fn tab_header(tab: i32) -> (&'static str, &'static str) {
    match tab {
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
            "Kurulum izleme oturumları ve sistem değişiklikleri.",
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
    }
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

fn junk_label(kind: models::JunkKind) -> &'static str {
    match kind {
        models::JunkKind::File => "Dosya",
        models::JunkKind::Dir => "Klasör",
        models::JunkKind::Shortcut => "Kısayol",
        models::JunkKind::RegKey => "Kayıt anahtarı",
        models::JunkKind::RegValue => "Kayıt değeri",
        models::JunkKind::Service => "Servis",
        models::JunkKind::Task => "Görev",
        models::JunkKind::Prefetch => "Prefetch",
        models::JunkKind::FirewallRule => "Güvenlik duvarı",
    }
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
        3 => {
            let sessions = monitor::list_sessions();
            Ok(TabLoad::Rows(
                sessions
                    .into_iter()
                    .map(|s| UiRow {
                        id: SharedString::from(s.id),
                        title: SharedString::from(s.installer),
                        subtitle: SharedString::from(format!("{} değişiklik", s.items.len())),
                        badge: SharedString::from(format!("Çıkış: {}", s.exit_code.unwrap_or(0))),
                        size_text: SharedString::default(),
                        date_text: SharedString::from(s.created_at),
                        is_protected: false,
                        enabled: true,
                        has_toggle: false,
                        has_folder: false,
                        folder_path: SharedString::default(),
                        has_remove: false,
                        remove_label: SharedString::default(),
                    })
                    .collect(),
            ))
        }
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
                        remove_label: SharedString::from("Kaldır"),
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
                        remove_label: SharedString::from("Sil"),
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
                            remove_label: SharedString::from("Kaldır"),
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
                        subtitle: SharedString::from(format!("{} öğe", s.items.len())),
                        badge: SharedString::from(if s.restored {
                            "Geri yüklendi"
                        } else {
                            "Karantina"
                        }),
                        size_text: SharedString::default(),
                        date_text: SharedString::from(s.created_at),
                        is_protected: false,
                        enabled: true,
                        has_toggle: false,
                        has_folder: false,
                        folder_path: SharedString::default(),
                        has_remove: !s.restored,
                        remove_label: SharedString::from("Geri Yükle"),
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
                        subtitle: SharedString::from(format!("{} öğe", h.item_count)),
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
        ui.set_status_text(SharedString::from("Yükleniyor..."));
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
                                subtitle: SharedString::from(format!("{} öğe", h.item_count)),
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
                            })
                            .collect();
                        st.all_apps = d.apps;
                        st.all_rows = recent_rows;
                        ui.set_rows(filter_rows(&st.all_rows, &st.query));
                        ui.set_status_text(SharedString::from("Sistem özeti güncellendi."));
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
                        ui.set_status_text(SharedString::from(format!(
                            "{total} uygulama listelendi."
                        )));
                    }
                    Ok(TabLoad::Rows(rows)) => {
                        if tab == 12 {
                            ui.set_status_text(SharedString::from("Silgi v0.1.0"));
                        } else if tab == 11 {
                            let cfg = settings::load();
                            ui.set_cfg_quarantine_days(cfg.quarantine_days as i32);
                            ui.set_cfg_restore_point(cfg.create_restore_point);
                            ui.set_cfg_quarantine_leftovers(cfg.quarantine_leftovers);
                            ui.set_cfg_language(cfg.language.clone().into());
                            ui.set_cfg_auto_scan_leftovers(cfg.scan_leftovers);
                            ui.set_cfg_deep_registry_scan(cfg.deep_registry_scan);
                            ui.set_cfg_confirm_before_delete(cfg.confirm_before_delete);
                            ui.set_cfg_close_running_apps(cfg.close_running_apps);
                            ui.set_cfg_show_system_apps(cfg.show_system_apps);
                            ui.set_cfg_compact_list(cfg.compact_list);
                            ui.set_cfg_auto_refresh(cfg.auto_refresh);
                            ui.set_status_text(SharedString::from("Ayarlar yüklendi."));
                        } else {
                            let count = rows.len();
                            st.all_rows = rows;
                            ui.set_rows(filter_rows(&st.all_rows, &st.query));
                            ui.set_status_text(SharedString::from(format!(
                                "{count} öğe listelendi."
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
                                remove_label: SharedString::from("Karantinaya Al"),
                            };
                            items_map.insert(item.id.clone(), item);
                            rows.push(row);
                        }
                        st.leftover_apps = owners;
                        st.leftover_items = items_map;
                        let count = rows.len();
                        st.all_rows = rows;
                        ui.set_rows(filter_rows(&st.all_rows, &st.query));
                        ui.set_status_text(SharedString::from(format!(
                            "{count} kalıntı bulundu. Seçtikleriniz karantinaya alınır."
                        )));
                    }
                    Err(err) => {
                        ui.set_status_text(SharedString::from(format!("Hata: {err}")));
                    }
                }
            }
        });
    });
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    ui.set_is_elevated(safety::is_elevated());
    ui.set_is_admin(safety::is_elevated());
    ui.set_app_version(SharedString::from(env!("CARGO_PKG_VERSION")));
    let state = Arc::new(Mutex::new(AppState::default()));

    spawn_load(ui.as_weak(), state.clone(), 0);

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
        ui.on_save_settings(
            move |days,
                  restore_point,
                  scan_leftovers,
                  quarantine_leftovers,
                  lang,
                  deep_registry_scan,
                  confirm_before_delete,
                  close_running_apps,
                  show_system_apps,
                  compact_list,
                  auto_refresh| {
                let ui_weak = ui_weak.clone();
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
                        cfg.quarantine_days = days.clamp(1, 365) as u32;
                        cfg.create_restore_point = restore_point;
                        cfg.scan_leftovers = scan_leftovers;
                        cfg.quarantine_leftovers = quarantine_leftovers;
                        cfg.language = lang.to_string();
                        cfg.deep_registry_scan = deep_registry_scan;
                        cfg.confirm_before_delete = confirm_before_delete;
                        cfg.close_running_apps = close_running_apps;
                        cfg.show_system_apps = show_system_apps;
                        cfg.compact_list = compact_list;
                        cfg.auto_refresh = auto_refresh;
                        settings::save(&cfg)
                    };
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_weak.upgrade() {
                            match res {
                                Ok(()) => {
                                    ui.set_status_text(SharedString::from("Ayarlar kaydedildi."))
                                }
                                Err(e) => {
                                    ui.set_status_text(SharedString::from(format!("Hata: {e}")))
                                }
                            }
                        }
                    });
                });
            },
        );
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_clear_cache_clicked(move || {
            inventory::invalidate_cache();
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_status_text(SharedString::from("Önbellek temizlendi."));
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
                            Ok(()) => ui.set_status_text(SharedString::from("Geçmiş temizlendi.")),
                            Err(e) => ui.set_status_text(SharedString::from(format!("Hata: {e}"))),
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
                                ui.set_status_text(SharedString::from("Güncellendi."));
                            }
                            Err(err) => {
                                ui.set_rows(filter_rows(&st.all_rows, &st.query));
                                ui.set_status_text(SharedString::from(format!("Hata: {err}")));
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
                ui.set_status_text(SharedString::from("İşlem yürütülüyor..."));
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
                                    format!(
                                        "{} öğe karantinaya alındı (oturum {}).",
                                        session.item_count, session.id
                                    )
                                })
                                .map_err(|e| e.to_string()),
                            _ => Err("Kalıntı kaydı artık mevcut değil.".into()),
                        }
                    }
                    6 => commands::uninstall_update(id_str.clone())
                        .map(|_| format!("{id_str} kaldırıldı.")),
                    7 => {
                        commands::remove_extension(id_str.clone()).map(|_| "Uzantı silindi.".into())
                    }
                    8 => {
                        if let Some((mgr, name)) = id_str.split_once(':') {
                            commands::uninstall_package(mgr.to_string(), name.to_string())
                                .map(|_| format!("{name} kaldırıldı."))
                        } else {
                            Err("Geçersiz paket kimliği".into())
                        }
                    }
                    9 => quarantine::restore(&id_str)
                        .map(|_| "Karantina geri yüklendi.".into())
                        .map_err(|e| e.to_string()),
                    _ => Err("Bu sekme için desteklenmiyor.".into()),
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
                                ui.set_status_text(SharedString::from(format!("Hata: {err}")));
                            }
                        }
                    }
                });
            });
        });
    }

    ui.run()
}
