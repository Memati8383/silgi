//! Turkish + English strings for everything the backend sends to the UI.
//!
//! The Slint markup translates its own static labels through `@tr()` and the
//! bundled gettext catalog in `translations/`. Strings that are assembled in
//! Rust (tab headers, status lines, row labels) cannot go through that
//! catalog, so they are looked up here. Turkish is the source language and
//! therefore also the fallback: a missing English entry never leaves the UI
//! blank.

/// Normalize a settings language code to one of the two supported languages.
pub fn normalize(code: &str) -> &'static str {
    if code.eq_ignore_ascii_case("en") {
        "en"
    } else {
        "tr"
    }
}

pub fn is_english(code: &str) -> bool {
    normalize(code) == "en"
}

/// Language selected in the settings file. Backend modules that do not receive
/// the settings object (uninstall worker, leftover scanner) read it here.
pub fn current() -> String {
    crate::core::settings::load().language
}

/// Translate using the language currently stored in settings.
pub fn auto(source: &str) -> String {
    t(&current(), source)
}

/// Like [`auto`], filling `{}` placeholders from left to right.
pub fn autof(source: &str, args: &[&str]) -> String {
    tf(&current(), source, args)
}

/// Translate a complete Turkish source string.
pub fn t(lang: &str, source: &str) -> String {
    if !is_english(lang) {
        return source.to_string();
    }
    EN.iter()
        .find(|(tr, _)| *tr == source)
        .map(|(_, en)| (*en).to_string())
        .unwrap_or_else(|| source.to_string())
}

/// Translate then fill `{}` placeholders from left to right.
pub fn tf(lang: &str, source: &str, args: &[&str]) -> String {
    let template = t(lang, source);
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template.as_str();
    for arg in args {
        match rest.find("{}") {
            Some(pos) => {
                out.push_str(&rest[..pos]);
                out.push_str(arg);
                rest = &rest[pos + 2..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// Turkish → English catalog for backend-generated text.
pub const EN: &[(&str, &str)] = &[
    // ---------------------------------------------------------------- tabs
    ("Anasayfa", "Home"),
    (
        "Sistem özeti, uygulama dağılımı ve hızlı işlemler.",
        "System summary, app distribution and quick actions.",
    ),
    ("Uygulamalar", "Apps"),
    (
        "Kurulu programları inceleyin, kaldırın ve geride kalanları temizleyin.",
        "Review installed programs, uninstall them and clean up what they leave behind.",
    ),
    ("Kalıntılar", "Leftovers"),
    (
        "Önceki kaldırmalardan kalan dosya ve kayıt defteri artıkları.",
        "Files and registry remnants left by earlier uninstalls.",
    ),
    ("İzleyici", "Monitor"),
    (
        "Kurulum izleme oturumları ve canlı sistem değişiklikleri.",
        "Install sessions and live system changes.",
    ),
    ("Başlangıç", "Startup"),
    (
        "Windows açılışında otomatik başlayan programlar ve görevler.",
        "Programs and tasks that start automatically with Windows.",
    ),
    ("Windows özellikleri", "Windows features"),
    (
        "İsteğe bağlı Windows bileşenlerini açın veya kapatın.",
        "Turn optional Windows components on or off.",
    ),
    ("Güncellemeler", "Updates"),
    (
        "Yüklü Windows güvenlik ve sistem güncellemeleri.",
        "Installed Windows security and system updates.",
    ),
    ("Tarayıcı uzantıları", "Browser extensions"),
    (
        "Chrome, Edge, Brave ve Firefox uzantılarını yönetin.",
        "Manage Chrome, Edge, Brave and Firefox extensions.",
    ),
    ("Paket yöneticileri", "Package managers"),
    (
        "Winget, Scoop ve Chocolatey paketlerini görüntüleyin ve kaldırın.",
        "View and remove Winget, Scoop and Chocolatey packages.",
    ),
    ("Karantina", "Quarantine"),
    (
        "Kaldırılan dosyaların yedekleri; gerekirse geri yükleyin.",
        "Backups of removed files; restore them if needed.",
    ),
    ("Geçmiş", "History"),
    (
        "Tamamlanan kaldırma ve temizlik işlemleri.",
        "Completed uninstall and cleanup operations.",
    ),
    ("Ayarlar", "Settings"),
    (
        "Silgi uygulama tercihleri ve güvenlik ayarları.",
        "Silgi preferences and safety settings.",
    ),
    ("Hakkında", "About"),
    (
        "Uygulama bilgileri, sürüm ve teknik detaylar.",
        "Application information, version and technical details.",
    ),
    // --------------------------------------------------------------- source
    ("Masaüstü (64-bit)", "Desktop (64-bit)"),
    ("Masaüstü (32-bit)", "Desktop (32-bit)"),
    ("Kullanıcı", "This user"),
    ("Taşınabilir", "Portable"),
    ("Masaüstü", "Desktop"),
    ("Microsoft Store", "Microsoft Store"),
    ("Windows özelliği", "Windows feature"),
    ("Windows güncellemesi", "Windows update"),
    ("Oyun", "Game"),
    ("Bilinmeyen", "Unknown"),
    // ------------------------------------------------------------ junk kinds
    ("Dosya", "File"),
    ("Klasör", "Folder"),
    ("Kısayol", "Shortcut"),
    ("Kayıt anahtarı", "Registry key"),
    ("Kayıt değeri", "Registry value"),
    ("Servis", "Service"),
    ("Görev", "Task"),
    ("Güvenlik duvarı", "Firewall rule"),
    // --------------------------------------------------------- history status
    ("Başarılı", "Success"),
    ("Kısmi", "Partial"),
    ("Başarısız", "Failed"),
    ("Kaldırıcı yok", "No uninstaller"),
    ("Bilinmiyor", "Unknown"),
    // ---------------------------------------------------------------- labels
    ("Kaldır", "Uninstall"),
    ("Karantinaya Al", "Quarantine"),
    ("Geri Yükle", "Restore"),
    ("Sil", "Delete"),
    ("Korumalı", "Protected"),
    ("Karantina", "Quarantine"),
    ("Geri yüklendi", "Restored"),
    ("Windows", "Windows"),
    ("Uygulama", "Application"),
    // ---------------------------------------------------------------- status
    ("Hazır", "Ready"),
    ("Yükleniyor...", "Loading..."),
    ("Sistem özeti güncellendi.", "System summary updated."),
    ("Ayarlar yüklendi.", "Settings loaded."),
    ("Ayarlar kaydedildi.", "Settings saved."),
    ("Önbellek temizlendi.", "Cache cleared."),
    ("Geçmiş temizlendi.", "History cleared."),
    ("Güncellendi.", "Updated."),
    ("İşlem yürütülüyor...", "Working..."),
    ("{} uygulama listelendi.", "{} apps listed."),
    ("{} öğe listelendi.", "{} items listed."),
    (
        "{} kalıntı bulundu. Seçtikleriniz karantinaya alınır.",
        "{} leftovers found. Selected items are moved to quarantine.",
    ),
    (
        "{} öğe karantinaya alındı (oturum {}).",
        "{} items quarantined (session {}).",
    ),
    ("{} kaldırıldı.", "{} removed."),
    ("{} silindi.", "{} deleted."),
    ("Uzantı silindi.", "Extension deleted."),
    ("Karantina geri yüklendi.", "Quarantine restored."),
    (
        "Kalıntı kaydı artık mevcut değil.",
        "The leftover record no longer exists.",
    ),
    ("Geçersiz paket kimliği", "Invalid package id"),
    (
        "Bu sekme için desteklenmiyor.",
        "Not supported for this tab.",
    ),
    ("Hata: {}", "Error: {}"),
    ("Silgi v{}", "Silgi v{}"),
    ("{} değişiklik", "{} changes"),
    ("Çıkış: {}", "Exit: {}"),
    ("{} öğe", "{} items"),
    // --------------------------------------------------------------- batch
    ("{} uygulama seçildi.", "{} apps selected."),
    ("Hazırlanıyor...", "Preparing..."),
    ("İptal ediliyor...", "Cancelling..."),
    ("{} / {} kaldırılıyor: {}", "Uninstalling {} / {}: {}"),
    ("{} / {} tamamlandı: {}", "Finished {} / {}: {}"),
    (
        "Toplu kaldırma tamamlandı: {} başarılı, {} hatalı.",
        "Batch uninstall finished: {} succeeded, {} failed.",
    ),
    (
        "Toplu kaldırma iptal edildi: {} başarılı, {} hatalı, {} atlandı.",
        "Batch uninstall cancelled: {} succeeded, {} failed, {} skipped.",
    ),
    ("Toplu kaldırma başarısız: {}", "Batch uninstall failed: {}"),
    // ----------------------------------------------------------- uninstall
    (
        "Uygulama bulunamadı. Liste yenilenmiş olabilir.",
        "Application not found. The list may have been refreshed.",
    ),
    ("Uygulama bulunamadı: {}", "Application not found: {}"),
    ("Uygulama bulunamadı.", "Application not found."),
    (
        "Kaldırmak için en az bir uygulama seçin.",
        "Select at least one application to uninstall.",
    ),
    (
        "Temizlenecek bir şey bulunamadı.",
        "Nothing to clean up was found.",
    ),
    ("İzlenen kurulum", "Monitored install"),
    ("İzleme oturumu bulunamadı.", "Monitor session not found."),
    (
        "Seçilen öğeler artık mevcut değil.",
        "The selected items no longer exist.",
    ),
    ("Geçersiz güncelleme numarası.", "Invalid update number."),
    (
        "Güncelleme kaldırma zaman aşımına uğradı.\n{}",
        "Removing the update timed out.\n{}",
    ),
    (
        "Güncelleme kaldırılamadı (çıkış kodu {}).\n{}",
        "The update could not be removed (exit code {}).\n{}",
    ),
    (
        "\nDeğişikliklerin tamamlanması için yeniden başlatma gerekli.",
        "\nA restart is required to finish the changes.",
    ),
    ("Geçersiz paket adı.", "Invalid package name."),
    (
        "bilinmeyen paket yöneticisi: {}",
        "unknown package manager: {}",
    ),
    (
        "Paket kaldırma zaman aşımına uğradı.\n{}",
        "Removing the package timed out.\n{}",
    ),
    (
        "Paket kaldırılamadı (çıkış kodu {}).\n{}",
        "The package could not be removed (exit code {}).\n{}",
    ),
    (
        "Dışa aktarılacak geçmiş kaydı yok.",
        "There is no history to export.",
    ),
    (
        "# Silgi — Kaldırma Raporu\n\n",
        "# Silgi — Uninstall Report\n\n",
    ),
    ("Oluşturulma: {}\n\n", "Generated: {}\n\n"),
    (
        "| Tarih | Uygulama | Durum | Öğe | Boyut | Karantina |\n",
        "| Date | Application | Status | Items | Size | Quarantine |\n",
    ),
    ("\n## Kaldırma günlükleri\n", "\n## Uninstall logs\n"),
    ("Kaldırma hazırlanıyor…", "Preparing uninstall…"),
    (
        "Geri yükleme noktası oluşturuluyor…",
        "Creating a restore point…",
    ),
    (
        "Microsoft Store paketi kaldırılıyor…",
        "Removing Microsoft Store package…",
    ),
    (
        "Steam kaldırma isteği gönderildi. İşlemi Steam üzerinden tamamlayın.",
        "Steam uninstall request sent. Finish the process in Steam.",
    ),
    (
        "Steam kaldırma isteği açılamadı: {}",
        "Could not open the Steam uninstall request: {}",
    ),
    (
        "Windows özelliği devre dışı bırakılıyor…",
        "Disabling the Windows feature…",
    ),
    (
        "Windows güncellemesi kaldırılıyor…",
        "Removing the Windows update…",
    ),
    (
        "Kayıtlı kaldırıcı yok. Kalıntıları inceledikten sonra zorla temizliği kullanın.",
        "No uninstaller is registered. Use force cleanup after reviewing the leftovers.",
    ),
    (
        "Kaldırma komutu eksik.",
        "The uninstall command is missing.",
    ),
    (
        "Uygulamanın kaldırıcısı çalıştırılıyor…",
        "Running the application's uninstaller…",
    ),
    (
        "Kaldırıcı zaman aşımına uğradı ve sonlandırıldı.\n",
        "The uninstaller timed out and was terminated.\n",
    ),
    ("Kaldırma doğrulanıyor…", "Verifying the removal…"),
    ("Kalıntılar taranıyor…", "Scanning for leftovers…"),
    (
        "Kaldırıcı kendi kayıt defteri girdisini silmedi.",
        "The uninstaller did not remove its own registry entry.",
    ),
    (
        "Kalıntılar kalıcı olarak siliniyor…",
        "Deleting leftovers permanently…",
    ),
    (
        "Kalıntılar karantinaya taşınıyor…",
        "Moving leftovers to quarantine…",
    ),
    ("Uygulama kaldırıldı.", "Application removed."),
    (
        "Kayıt girdisi kaldırıldı ancak kaldırıcı {} koduyla çıktı.",
        "The registry entry was removed but the uninstaller exited with code {}.",
    ),
    (
        "Kaldırıcı tamamlandı ancak uygulama hâlâ kayıtlı.",
        "The uninstaller finished but the application is still registered.",
    ),
    (
        "Kaldırıcı {} çıkış koduyla başarısız oldu.",
        "The uninstaller failed with exit code {}.",
    ),
    ("Geçersiz KB kimliği: {}", "Invalid KB identifier: {}"),
    (
        "Store paketinin tam adı eksik.",
        "The Store package full name is missing.",
    ),
    (
        "Bu uygulama için kayıtlı kaldırıcı yok. Zorla temizliği kullanın.",
        "No uninstaller is registered for this application. Use force cleanup.",
    ),
    (
        "Bu girdi Windows veya Silgi tarafından korumalı işaretlenmiş.",
        "This entry is marked protected by Windows or by Silgi.",
    ),
    (
        "Yükleyici türü bilinmiyor; sessiz anahtar çalışmayabilir.",
        "The installer type is unknown; the silent switch may not work.",
    ),
    (
        "Yönetici izni verilmedi; uygulama yeniden başlatılmadı.",
        "Elevation was not granted; the application was not restarted.",
    ),
    (
        "Yönetici olarak yeniden başlatılamadı: {}",
        "Could not restart as administrator: {}",
    ),
    // -------------------------------------------------------------- watcher
    ("Canlı izleme", "Live monitor"),
    ("Canlı izleme açık", "Live monitoring on"),
    ("Canlı izleme kapalı", "Live monitoring off"),
    ("Yeni yüklendi", "Newly installed"),
    ("Kaldırıldı", "Removed"),
    ("Yeni klasör", "New folder"),
    ("Kayıt defteri", "Registry"),
    ("Klasör değişikliği", "Folder change"),
    (
        "Son {} değişiklik gösteriliyor.",
        "Showing the last {} changes.",
    ),
    ("Henüz değişiklik yok.", "No changes yet."),
    ("Canlı izleme temizlendi.", "Live monitor cleared."),
    ("Canlı izlemeyi temizle", "Clear live monitor"),
    // -------------------------------------------------------------- updater
    ("Güncelleme denetleniyor...", "Checking for updates..."),
    ("Güncelleme bulundu: v{}", "Update available: v{}"),
    (
        "En son sürümü kullanıyorsunuz (v{}).",
        "You are on the latest version (v{}).",
    ),
    (
        "Henüz yayınlanmış bir sürüm yok.",
        "No release has been published yet.",
    ),
    (
        "Güncelleme denetlenemedi: {}",
        "Could not check for updates: {}",
    ),
    ("Güncelleme indiriliyor...", "Downloading update..."),
    ("Güncelleme hazırlanıyor...", "Preparing update..."),
    (
        "Güncelleme uygulandı. Silgi yeniden başlatılıyor...",
        "Update applied. Restarting Silgi...",
    ),
    (
        "Güncelleme uygulanamadı: {}",
        "Could not apply the update: {}",
    ),
    ("Güncelleme", "Update"),
    ("Şimdi güncelle", "Update now"),
    ("Yeniden dene", "Retry"),
    ("Güncellemeleri denetle", "Check for updates"),
    ("Otomatik güncelleme denetimi", "Automatic update checks"),
    (
        "Açılışta yeni sürüm olup olmadığını denetler; indirme sizin onayınızla başlar.",
        "Checks for a new version at startup; downloading still needs your approval.",
    ),
    ("Sürüm {}", "Version {}"),
    ("Yeni sürüm: v{}", "New version: v{}"),
    ("Güncelleme notları", "Release notes"),
    // -------------------------------------------------------------- startup
    ("Yönetici izni var", "Administrator"),
    ("Yönetici izni yok", "Standard user"),
];
