"""Settings tests: values survive a real restart through settings.json."""

from __future__ import annotations

import time

from support import settings_value, wait_for_settings


def test_quarantine_days_and_switch_persist(app, data_dir):
    app.open_settings()

    app.wait_text("30 gün")
    app.click_name("+")
    wait_for_settings(data_dir, "quarantineDays", 31)
    app.wait_text("31 gün")

    # Seeded off in conftest.py, so a click must turn it on and write true.
    app.click_name("Derin kayıt defteri taraması")
    wait_for_settings(data_dir, "deepRegistryScan", True)

    app.restart()
    app.open_settings()
    app.wait_text("31 gün")

    # The switch must be restored as ON. Clicking it now must write false,
    # which only works when the UI loaded the persisted true value.
    app.click_name("Derin kayıt defteri taraması")
    wait_for_settings(data_dir, "deepRegistryScan", False)


def test_rapid_toggles_leave_consistent_file(app, data_dir):
    app.open_settings()
    app.wait_text("Ayarlar yüklendi.")

    switch = app.find("Otomatik yenile")
    assert switch is not None

    for _ in range(4):
        app.click_elem(switch, settle=0.05)
    time.sleep(1.0)

    # Four clicks return to the seeded value and the file must stay valid.
    wait_for_settings(data_dir, "autoRefresh", False, timeout=15)
    assert settings_value(data_dir, "quarantineDays") == 30


def test_minimum_window_size_keeps_settings_usable(app):
    app.resize_client(900, 600)
    client = app.client_rect()
    assert client.right - client.left >= 900
    assert client.bottom - client.top >= 600

    sidebar_x = client.left + 120
    settings_nav = app.wait_until(
        lambda: app.find("Ayarlar"),
        timeout=10,
        message="settings navigation missing",
    )
    if not app.visible(settings_nav):
        app.scroll_at(sidebar_x, client.top + 300, ticks=10)
    settings_nav = app.find("Ayarlar")
    assert settings_nav is not None and app.visible(settings_nav)
    app.click_elem(settings_nav)

    app.wait_text("Ayarlar yüklendi.", timeout=30)
    assert app.has_text("Karantina saklama süresi")

    # The maintenance card lives at the bottom; it must be reachable by
    # scrolling in a 900x600 window.
    content_x = client.left + (client.right - client.left) // 2
    content_y = client.top + (client.bottom - client.top) // 2
    card = app.scroll_until_visible(
        lambda: app.find("Bakım ve Veri", "Text"),
        content_x,
        content_y,
        max_ticks=30,
    )
    assert card is not None, "settings content cannot be scrolled at 900x600"
