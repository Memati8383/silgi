"""Smoke tests: the real Slint window starts, renders and navigates."""

from __future__ import annotations

PAGES = [
    ("Uygulamalar", "Kurulu programları inceleyin, kaldırın ve geride kalanları temizleyin."),
    ("Kalıntılar", "Önceki kaldırmalardan kalan dosya ve kayıt defteri artıkları."),
    ("İzleyici", "Kurulum izleme oturumları ve canlı sistem değişiklikleri."),
    ("Başlangıç", "Windows açılışında otomatik başlayan programlar ve görevler."),
    ("Windows özellikleri", "İsteğe bağlı Windows bileşenlerini açın veya kapatın."),
    ("Güncellemeler", "Yüklü Windows güvenlik ve sistem güncellemeleri."),
    ("Tarayıcı uzantıları", "Chrome, Edge, Brave ve Firefox uzantılarını yönetin."),
    ("Paket yöneticileri", "Winget, Scoop ve Chocolatey paketlerini görüntüleyin ve kaldırın."),
    ("Karantina", "Kaldırılan dosyaların yedekleri; gerekirse geri yükleyin."),
    ("Geçmiş", "Tamamlanan kaldırma ve temizlik işlemleri."),
    ("Ayarlar", "Silgi uygulama tercihleri ve güvenlik ayarları."),
    ("Hakkında", "Uygulama bilgileri, sürüm ve teknik detaylar."),
]


def test_window_starts_with_dashboard(app):
    assert "Silgi" in app.win.window_text()

    for label in (
        "Kurulu uygulama",
        "Toplam boyut",
        "Başlangıç (Etkin / Toplam)",
        "Tarayıcı uzantısı",
        "Son İşlemler",
    ):
        assert app.has_text(label), f"dashboard label missing: {label}"

    assert app.find("Yenile") is not None
    assert app.find("Ayarlar") is not None


def test_sidebar_navigation_shows_every_page(app):
    # Anasayfa is the startup page; walk through the rest of the sidebar.
    for label, subtitle in PAGES:
        app.navigate(label, subtitle)
        assert app.has_text(subtitle), f"{label} page did not render"


def test_sidebar_can_collapse_and_expand(app):
    app.click_name("Kenar çubuğunu daralt")
    app.wait_until(
        lambda: not app.has_text("KİTAPLIK"),
        timeout=10,
        message="sidebar did not collapse",
    )

    toggle = app.wait_until(
        lambda: app.find("Kenar çubuğunu genişlet"),
        timeout=10,
        message="expanded sidebar toggle not found",
    )
    app.click_elem(toggle)
    app.wait_text("KİTAPLIK", timeout=10)
