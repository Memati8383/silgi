"""End-to-end removal flow for the fake application.

`test/fake-app.ps1` installs a throwaway app under HKCU (no admin required).
The uninstaller only removes its Add/Remove Programs entry on purpose; the
leftover folder, registry key and Run entry are left for quarantine.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from support import read_history, uninstall_key_exists, wait_for_history


def _open_fake_app(app, fake_app: str) -> None:
    app.open_apps()
    app.search(fake_app)
    app.wait_text(fake_app, timeout=40)


def _quarantined_items(data_dir: Path) -> list[dict]:
    quarantine = Path(data_dir) / "quarantine"
    manifests = list(quarantine.glob("*/manifest.json")) if quarantine.is_dir() else []
    items: list[dict] = []
    for manifest in manifests:
        try:
            session = json.loads(manifest.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            continue
        items.extend(session.get("items", []))
    return items


def test_confirmation_cancel_keeps_app_installed(fake_app, app):
    _open_fake_app(app, fake_app)

    app.click_elem(app.row_action("Kaldır"))
    app.wait_until(
        app.modal_open,
        timeout=15,
        message="confirmation dialog did not open",
    )
    assert "Onay gerekli" in app.texts()
    assert app.has_text(f"{fake_app} için Kaldır işlemi uygulanacak.")

    app.click_name("Vazgeç")
    app.wait_no_text("Onay gerekli", timeout=10)

    assert uninstall_key_exists(), "cancel must not remove the fake application"
    assert read_history(app.data_dir) == [], "cancel must not write a history entry"


def test_confirm_removes_app_and_records_history(fake_app, app, data_dir):
    _open_fake_app(app, fake_app)

    app.click_elem(app.row_action("Kaldır"))
    app.wait_text("Onay gerekli", timeout=15)
    app.click_elem(app.modal_confirm())

    # The Rust side re-reads the registry after the uninstaller exits, so a
    # missing key is the authoritative success signal.
    app.wait_until(
        lambda: not uninstall_key_exists(),
        timeout=120,
        message="fake application uninstall key still exists",
    )

    entry = wait_for_history(data_dir, fake_app, timeout=120)
    assert entry["status"] in {"success", "partial"}, entry
    assert entry["appName"] == fake_app

    # And the row must leave the list, not stay behind as a stale entry.
    app.wait_until(
        lambda: fake_app not in app.texts(),
        timeout=60,
        message="removed application is still listed",
    )


def test_removed_app_can_be_scanned_as_leftover(fake_app, app, data_dir):
    """After removal the leftover scanner can still see the fake leftovers."""
    _open_fake_app(app, fake_app)
    app.click_elem(app.row_action("Kaldır"))
    app.wait_text("Onay gerekli", timeout=15)
    app.click_elem(app.modal_confirm())
    app.wait_until(lambda: not uninstall_key_exists(), timeout=120)

    entry = wait_for_history(data_dir, fake_app, timeout=120)
    assert entry["status"] in {"success", "partial"}

    # With leftovers quarantined by default, at least one quarantine session
    # must exist for the fake app's folder/registry key/startup entry.
    items = _quarantined_items(data_dir)
    assert items, "leftovers were not quarantined"
    assert any(
        "SilgiTest" in json.dumps(item, ensure_ascii=False) for item in items
    ), f"no fake app leftovers found: {items}"


@pytest.mark.parametrize("query", ["silgi test", "SILGI TEST"])
def test_search_is_case_insensitive(fake_app, app, query):
    app.open_apps()
    app.search(query)
    app.wait_text(fake_app, timeout=40)
    assert app.find_all("Kaldır")
