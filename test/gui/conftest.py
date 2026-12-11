"""pytest fixtures for the Silgi desktop E2E suite."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from support import (
    DEFAULT_SETTINGS,
    FAKE_APP_NAME,
    SilgiApp,
    run_fake_app,
    uninstall_key_exists,
)


@pytest.fixture()
def data_dir(tmp_path: Path) -> Path:
    """Isolated Silgi data directory with deterministic settings."""
    directory = tmp_path / "silgi-data"
    directory.mkdir()
    (directory / "settings.json").write_text(
        json.dumps(DEFAULT_SETTINGS, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    return directory


@pytest.fixture()
def app(data_dir: Path):
    """Launched Silgi window using the isolated data directory."""
    instance = SilgiApp(data_dir)
    instance.start()
    try:
        yield instance
    finally:
        instance.stop()


@pytest.fixture()
def fake_app():
    """Install the safe fake application and remove every trace afterwards.

    Request it *before* `app` in a test signature: the inventory is read when
    the window starts, so the fake app must exist by then.
    """
    run_fake_app()
    try:
        yield FAKE_APP_NAME
    finally:
        run_fake_app("-Remove")
        if uninstall_key_exists():  # pragma: no cover - safety net
            raise AssertionError("fake application uninstall key survived cleanup")
