"""End-to-end coverage for the 0.2 features.

- Turkish/English localization (instant switch + persistence across restart)
- light/dark theme switching
- batch uninstall from the Uygulamalar list
- live install monitoring
- update check against a local release endpoint
"""

from __future__ import annotations

import json
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import pytest

from support import (
    FAKE_APP_NAME,
    SilgiApp,
    run_fake_app,
    wait_for_history,
    wait_for_settings,
)

SETTINGS_SUBTITLE_TR = "Silgi uygulama tercihleri ve güvenlik ayarları."
SETTINGS_SUBTITLE_EN = "Silgi preferences and safety settings."


def _open_settings_tall(app) -> None:
    """Open Settings with enough height for the language/theme card."""
    app.resize_client(1280, 900)
    app.open_settings()


def _scroll_to(app, name: str, control_type: str = "Button"):
    """Scroll the settings content until `name` sits well inside the window.

    Slint only exposes scroll content near the viewport, and an element that
    merely overlaps the window edge can still be clipped by the ScrollView, so
    the element has to be centred before it can be clicked reliably.
    """
    client = app.client_rect()
    content_x = client.left + (client.right - client.left) // 2
    content_y = client.top + (client.bottom - client.top) // 2
    for _ in range(30):
        elem = app.find(name, control_type)
        if elem is not None:
            rect = elem.rectangle()
            center = (rect.top + rect.bottom) // 2
            if client.top + 90 < center < client.bottom - 110:
                return elem
        app.scroll_at(content_x, content_y, 1, settle=0.1)
    assert False, f"{name!r} is not reachable by scrolling"


# --------------------------------------------------------------------------
# Localization
# --------------------------------------------------------------------------
def test_language_switch_is_instant_and_persists(app, data_dir):
    _open_settings_tall(app)
    assert app.has_text(SETTINGS_SUBTITLE_TR)

    app.click_elem(_scroll_to(app, "English"))
    # Persistence is the authoritative signal that the click registered; the
    # visible labels then follow from the same save.
    wait_for_settings(data_dir, "language", "en")
    # Static labels come from the bundled gettext catalog, backend labels from
    # the Rust table; both must switch without a restart.
    app.wait_text("Language and theme", timeout=20)
    app.wait_text(SETTINGS_SUBTITLE_EN, timeout=20)

    app.restart()
    app.wait_text("Installed apps", timeout=40)
    _open_settings_tall(app)
    app.wait_text("Language and theme", timeout=30)
    assert app.has_text(SETTINGS_SUBTITLE_EN)

    # Switching back must restore Turkish just as quickly.
    app.click_elem(_scroll_to(app, "Türkçe"))
    wait_for_settings(data_dir, "language", "tr")
    app.wait_text("Dil ve Tema", timeout=20)
    app.wait_text(SETTINGS_SUBTITLE_TR, timeout=20)


# --------------------------------------------------------------------------
# Theme
# --------------------------------------------------------------------------
def _brightness(app, x: int, y: int) -> float:
    image = app.win.capture_as_image()
    pixel = image.getpixel((x, y))
    return sum(pixel[:3]) / 3.0


def test_theme_buttons_recolour_the_window_and_persist(app, data_dir):
    _open_settings_tall(app)
    time.sleep(0.5)

    app.click_elem(_scroll_to(app, "Açık"))
    wait_for_settings(data_dir, "theme", "light")
    time.sleep(0.8)
    assert _brightness(app, 660, 100) > 200, "light theme background is not light"

    app.click_elem(_scroll_to(app, "Koyu"))
    wait_for_settings(data_dir, "theme", "dark")
    time.sleep(0.8)
    assert _brightness(app, 660, 100) < 70, "dark theme background is not dark"

    app.restart()
    app.resize_client(1280, 860)
    app.open_settings()
    app.wait_text("Ayarlar yüklendi.", timeout=30)
    time.sleep(0.8)
    assert _brightness(app, 660, 100) < 70, "dark theme was not restored"


# --------------------------------------------------------------------------
# Batch uninstall
# --------------------------------------------------------------------------
def test_batch_uninstall_removes_every_selected_app(fake_app, app, data_dir):
    app.open_apps()
    app.search(fake_app)
    app.wait_text(fake_app, timeout=40)

    checkbox = app.wait_until(
        lambda: app.find(fake_app, control_type="CheckBox"),
        timeout=15,
        message="row checkbox not found",
    )
    app.click_elem(checkbox)
    app.wait_text("1 seçili", timeout=10)

    app.click_name("Seçilenleri kaldır")
    app.wait_text("Onay gerekli", timeout=15)
    app.wait_text("1 uygulama kaldırılacak. Devam edilsin mi?", timeout=10)
    app.click_elem(app.modal_confirm("Seçilenleri Kaldır"))

    entry = wait_for_history(data_dir, fake_app, timeout=180)
    assert entry["status"] in {"success", "partial"}, entry
    app.wait_until(
        lambda: fake_app not in app.texts(),
        timeout=60,
        message="batch-removed application is still listed",
    )
    assert app.has_text("Toplu kaldırma tamamlandı: 1 başarılı, 0 hatalı.")


# --------------------------------------------------------------------------
# Live monitoring
# --------------------------------------------------------------------------
def test_live_monitor_reports_a_new_install(app):
    app.navigate("İzleyici", "Kurulum izleme oturumları ve canlı sistem değişiklikleri.")
    app.wait_text("Canlı izleme açık", timeout=30)

    # The baseline snapshot was taken at startup, so this install must surface
    # as a new event within the 5 s watcher / 3 s UI cadence.
    run_fake_app()
    try:
        app.wait_text(FAKE_APP_NAME, timeout=90)
        assert app.has_text("Yeni yüklendi")
        assert app.has_text("Canlı izleme açık")
    finally:
        run_fake_app("-Remove")


# --------------------------------------------------------------------------
# Update check
# --------------------------------------------------------------------------
class _ReleaseHandler(BaseHTTPRequestHandler):
    payload: dict = {}

    def do_GET(self):  # noqa: N802 - BaseHTTPRequestHandler API
        body = json.dumps(type(self).payload).encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):  # silence test output
        return


@pytest.fixture()
def release_server():
    server = ThreadingHTTPServer(("127.0.0.1", 0), _ReleaseHandler)
    server.daemon_threads = True
    _ReleaseHandler.payload = {
        "tag_name": "v9.9.9",
        "name": "Silgi 9.9.9",
        "html_url": "https://example.invalid/silgi",
        "assets": [
            {
                "name": "silgi-9.9.9-x86_64-pc-windows-msvc.zip",
                "browser_download_url": "https://example.invalid/silgi.zip",
                "size": 1234,
                "digest": None,
            }
        ],
    }
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        yield f"http://127.0.0.1:{server.server_address[1]}/releases/latest"
    finally:
        server.shutdown()
        server.server_close()


def test_update_check_finds_newer_release(data_dir, release_server):
    instance = SilgiApp(
        data_dir,
        env_extra={
            "SILGI_UPDATE_API": release_server,
            "SILGI_NO_UPDATE_CHECK": "1",
        },
    )
    instance.start()
    try:
        instance.open_settings()
        button = _scroll_to(instance, "Güncellemeleri denetle")
        instance.click_elem(button)

        instance.wait_until(
            lambda: instance.has_text("Güncelleme bulundu: v9.9.9")
            or any("denetlenemedi" in t for t in instance.texts()),
            timeout=40,
            message="update check produced no result text",
        )
        instance.wait_text("Güncelleme bulundu: v9.9.9", timeout=10)
        assert instance.has_text("Yeni sürüm: v9.9.9")
        assert instance.find("Şimdi güncelle") is not None
    finally:
        instance.stop()
