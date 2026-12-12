//! Pure presentation helpers shared by the desktop binary.
//!
//! Formatting, text folding and source/status labels used to live inside
//! `silgi-slint.rs`, where they could not be tested. Keeping them here (with the
//! language passed in explicitly) makes the window code a thin adapter over
//! testable functions and leaves no business rules in the UI layer.

use crate::core::i18n;
use crate::core::models::{AppEntry, AppSource, JunkKind};

/// Human-readable byte size: `1.5 MB`, `24.1 GB`, `0 B`.
pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".into();
    }
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let value = bytes as f64;
    if value >= GB {
        format!("{:.0} GB", value / GB)
    } else if value >= MB {
        format!("{:.1} MB", value / MB)
    } else if value >= KB {
        format!("{:.1} KB", value / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Case- and accent-insensitive form used for search. Turkish dotless `ı`
/// folds to `i`, and the combining dot of `İ` is dropped.
pub fn fold(value: &str) -> String {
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

/// The application-tab filter is an index in the Slint UI; this is the only
/// place that knows what each index means.
pub fn app_matches_filter(app: &AppEntry, filter: i32) -> bool {
    match filter {
        1 => matches!(
            app.source,
            AppSource::Registry64 | AppSource::Registry32 | AppSource::RegistryUser
        ),
        2 => matches!(app.source, AppSource::Store),
        3 => matches!(app.source, AppSource::Steam),
        4 => matches!(
            app.source,
            AppSource::Scoop | AppSource::Chocolatey | AppSource::Winget
        ),
        5 => matches!(app.source, AppSource::Portable),
        _ => true,
    }
}

/// `2026-12-12T06:00:00+03:00` → `2026-12-12 06:00`, which fits the date
/// column instead of being clipped after the hour.
pub fn short_timestamp(value: &str) -> String {
    let trimmed = value.trim();
    if let Some((date, rest)) = trimmed.split_once('T') {
        let time: String = rest.chars().take(5).collect();
        return format!("{date} {time}");
    }
    trimmed.to_string()
}

/// Localized label for the inventory source badge.
pub fn source_label(lang: &str, source: &AppSource) -> String {
    let source = match source {
        AppSource::Registry64 => "Masaüstü (64-bit)",
        AppSource::Registry32 => "Masaüstü (32-bit)",
        AppSource::RegistryUser => "Kullanıcı",
        AppSource::Store => "Microsoft Store",
        AppSource::Steam => "Steam",
        AppSource::Portable => "Taşınabilir",
        AppSource::Scoop => "Scoop",
        AppSource::Chocolatey => "Chocolatey",
        AppSource::Winget => "Winget",
        _ => "Masaüstü",
    };
    i18n::t(lang, source)
}

/// Localized label for a history status code.
pub fn history_status_label(lang: &str, status: &str) -> String {
    let source = match status {
        "success" => "Başarılı",
        "partial" => "Kısmi",
        "failed" => "Başarısız",
        "no_uninstaller" => "Kaldırıcı yok",
        _ => "Bilinmiyor",
    };
    i18n::t(lang, source)
}

/// Localized label for a leftover kind.
pub fn junk_label(lang: &str, kind: JunkKind) -> String {
    let source = match kind {
        JunkKind::File => "Dosya",
        JunkKind::Dir => "Klasör",
        JunkKind::Shortcut => "Kısayol",
        JunkKind::RegKey => "Kayıt anahtarı",
        JunkKind::RegValue => "Kayıt değeri",
        JunkKind::Service => "Servis",
        JunkKind::Task => "Görev",
        JunkKind::Prefetch => "Prefetch",
        JunkKind::FirewallRule => "Güvenlik duvarı",
    };
    i18n::t(lang, source)
}

/// Localized title and subtitle for a tab.
pub fn tab_header(lang: &str, tab: i32) -> (String, String) {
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
    (i18n::t(lang, title), i18n::t(lang, subtitle))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::AppSource;

    #[test]
    fn bytes_use_binary_units() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_bytes(3 * 1024 * 1024 * 1024), "3 GB");
    }

    #[test]
    fn fold_handles_turkish_dotted_and_dotless_i() {
        assert_eq!(fold("İzleyici"), "izleyici");
        assert_eq!(fold("KALINTI"), "kalinti");
        assert_eq!(fold("Isı"), "isi");
    }

    #[test]
    fn timestamp_keeps_the_date_and_minutes() {
        assert_eq!(
            short_timestamp("2026-12-12T06:00:00+03:00"),
            "2026-12-12 06:00"
        );
        assert_eq!(short_timestamp("2026-12-12"), "2026-12-12");
    }

    #[test]
    fn filters_match_their_source_group() {
        let mut app = AppEntry {
            id: "test".into(),
            name: "Test".into(),
            source: AppSource::Registry64,
            ..Default::default()
        };
        assert!(app_matches_filter(&app, 0));
        assert!(app_matches_filter(&app, 1));
        assert!(!app_matches_filter(&app, 2));
        app.source = AppSource::Winget;
        assert!(app_matches_filter(&app, 4));
        assert!(!app_matches_filter(&app, 5));
        app.source = AppSource::Portable;
        assert!(app_matches_filter(&app, 5));
    }

    #[test]
    fn labels_are_translated_through_the_catalog() {
        assert_eq!(source_label("tr", &AppSource::Store), "Microsoft Store");
        assert_eq!(
            source_label("en", &AppSource::Registry64),
            "Desktop (64-bit)"
        );
        assert_eq!(history_status_label("en", "success"), "Success");
        assert_eq!(junk_label("en", JunkKind::RegKey), "Registry key");
    }
}
