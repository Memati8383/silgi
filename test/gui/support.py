"""Shared helpers for the Silgi Windows desktop E2E tests.

The tests drive the real Slint window through UI Automation. Slint exposes a
read-only accessibility tree, so controls are located by accessible name and
activated with real mouse input instead of UIA Invoke patterns.
"""

from __future__ import annotations

import ctypes
import json
import os
import subprocess
import time
from ctypes import wintypes
from pathlib import Path
from typing import Callable

import pytest
from pywinauto import Application, keyboard

ROOT = Path(__file__).resolve().parents[2]
APP_PATH = Path(
    os.environ.get(
        "SILGI_APP_PATH",
        ROOT / "src-tauri" / "target" / "debug" / "silgi-slint.exe",
    )
)
if not APP_PATH.is_absolute():
    APP_PATH = (ROOT / APP_PATH).resolve()
FAKE_APP = ROOT / "test" / "fake-app.ps1"

FAKE_APP_NAME = "Silgi Test App"
UNINSTALL_KEY = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\SilgiTestApp"

# The defaults mirror `Settings::default()`. Tests pre-seed the file so every
# run starts from the same state and no restore point is created.
DEFAULT_SETTINGS = {
    "language": "tr",
    "theme": "system",
    "createRestorePoint": False,
    "scanLeftovers": True,
    "quietByDefault": False,
    "includeStore": True,
    "includePortable": True,
    "includeHidden": False,
    "quarantineDays": 30,
    "autoPruneQuarantine": True,
    "quarantineLeftovers": True,
    "confirmBeforeDelete": True,
    "deepRegistryScan": False,
    "closeRunningApps": False,
    "showSystemApps": False,
    "compactList": False,
    "autoRefresh": False,
    "autoUpdate": False,
    "realTimeMonitor": True,
}

user32 = ctypes.windll.user32
MOUSEEVENTF_LEFTDOWN = 0x0002
MOUSEEVENTF_LEFTUP = 0x0004
MOUSEEVENTF_WHEEL = 0x0800
WHEEL_DELTA = 120


class RECT(ctypes.Structure):
    _fields_ = [
        ("left", wintypes.LONG),
        ("top", wintypes.LONG),
        ("right", wintypes.LONG),
        ("bottom", wintypes.LONG),
    ]


def read_settings(data_dir: Path) -> dict | None:
    path = Path(data_dir) / "settings.json"
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None


def settings_value(data_dir: Path, key: str):
    data = read_settings(data_dir)
    return None if data is None else data.get(key)


def read_history(data_dir: Path) -> list[dict]:
    path = Path(data_dir) / "history.json"
    try:
        entries = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return []
    return entries if isinstance(entries, list) else []


def uninstall_key_exists() -> bool:
    import winreg

    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, UNINSTALL_KEY):
            return True
    except OSError:
        return False


def run_fake_app(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(
        [
            "powershell",
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            str(FAKE_APP),
            *args,
        ],
        check=True,
        capture_output=True,
        text=True,
    )


def _overlap(rect, window_rect) -> tuple[int, int, int, int] | None:
    left = max(rect.left, window_rect.left)
    top = max(rect.top, window_rect.top)
    right = min(rect.right, window_rect.right)
    bottom = min(rect.bottom, window_rect.bottom)
    if right - left < 2 or bottom - top < 2:
        return None
    return left, top, right, bottom


class SilgiApp:
    """Small page object around the Silgi main window."""

    def __init__(self, data_dir: Path, env_extra: dict | None = None):
        self.data_dir = Path(data_dir)
        self.env_extra = env_extra or {}
        self.proc: subprocess.Popen | None = None
        self.app: Application | None = None
        self.win = None

    # ------------------------------------------------------------------
    # Lifecycle
    # ------------------------------------------------------------------
    def start(self, timeout: float = 60.0) -> "SilgiApp":
        if not APP_PATH.is_file():
            pytest.fail(
                f"Silgi executable not found: {APP_PATH}. "
                "Run `cargo build --bin silgi-slint` first or set SILGI_APP_PATH."
            )

        self.data_dir.mkdir(parents=True, exist_ok=True)
        env = os.environ.copy()
        env["SILGI_DATA_DIR"] = str(self.data_dir)
        env.update(self.env_extra)
        self.proc = subprocess.Popen(
            [str(APP_PATH)], cwd=str(ROOT), env=env
        )

        deadline = time.time() + timeout
        last_error: Exception | None = None
        while time.time() < deadline:
            if self.proc.poll() is not None:
                pytest.fail(
                    f"Silgi exited during startup with code {self.proc.returncode}"
                )
            try:
                self.app = Application(backend="uia").connect(
                    process=self.proc.pid, timeout=2
                )
                self.win = self.app.top_window()
                self.win.wait("visible", timeout=5)
                break
            except Exception as exc:  # noqa: BLE001 - retry until timeout
                last_error = exc
                time.sleep(0.5)
        else:
            pytest.fail(f"Silgi window did not appear: {last_error}")

        # The dashboard labels appear immediately; wait until the first
        # inventory load finished (the refresh button leaves its loading
        # state) so navigation clicks are not sent into a still-settling window.
        # Both languages are accepted because the UI can start in either.
        self.wait_until(
            lambda: self.has_text("Kurulu uygulama") or self.has_text("Installed apps"),
            timeout=timeout,
            message="dashboard did not render",
        )
        self.wait_until(
            lambda: self.find("Yenile") or self.find("Refresh"),
            timeout=timeout,
            message="initial inventory load did not finish",
        )
        time.sleep(0.4)
        return self

    def stop(self) -> None:
        if self.proc is not None and self.proc.poll() is None:
            self.proc.kill()
            try:
                self.proc.wait(timeout=10)
            except subprocess.TimeoutExpired:
                pytest.fail("Silgi process did not exit after kill")
        self.proc = None
        self.app = None
        self.win = None

    def restart(self) -> None:
        self.stop()
        self.start()

    # ------------------------------------------------------------------
    # Window handling
    # ------------------------------------------------------------------
    def focus(self) -> None:
        try:
            self.win.set_focus()
        except Exception:  # noqa: BLE001 - foreground lock is best effort
            pass

    def hwnd(self) -> int:
        return int(self.win.element_info.handle)

    def resize_client(self, width: int, height: int) -> None:
        """Resize so the *client* area is exactly `width` x `height`."""
        hwnd = self.hwnd()
        outer = RECT()
        client = RECT()
        user32.GetWindowRect(hwnd, ctypes.byref(outer))
        user32.GetClientRect(hwnd, ctypes.byref(client))
        extra_w = (outer.right - outer.left) - client.right
        extra_h = (outer.bottom - outer.top) - client.bottom
        user32.MoveWindow(
            hwnd,
            outer.left,
            outer.top,
            width + extra_w,
            height + extra_h,
            True,
        )
        time.sleep(0.8)

    def client_rect(self):
        return self.win.rectangle()

    def visible(self, elem) -> bool:
        return _overlap(elem.rectangle(), self.client_rect()) is not None

    # ------------------------------------------------------------------
    # Element queries
    # ------------------------------------------------------------------
    def elements(self, control_type: str | None = None) -> list:
        try:
            found = self.win.descendants()
        except Exception:  # noqa: BLE001 - tree can change while enumerating
            return []
        if control_type is None:
            return found
        return [
            e
            for e in found
            if e.element_info.control_type == control_type
        ]

    def find(
        self,
        name: str,
        control_type: str = "Button",
        index: int = 0,
    ):
        matches = [
            e
            for e in self.elements(control_type)
            if e.element_info.name == name
        ]
        matches.sort(key=lambda e: e.rectangle().left)
        if index >= len(matches):
            return None
        return matches[index]

    def find_all(self, name: str, control_type: str = "Button") -> list:
        return [
            e
            for e in self.elements(control_type)
            if e.element_info.name == name
        ]

    def texts(self) -> list[str]:
        return [e.element_info.name for e in self.elements("Text")]

    def has_text(self, text: str) -> bool:
        return text in self.texts()

    def texts_containing(self, fragment: str) -> list[str]:
        return [t for t in self.texts() if fragment in t]

    # ------------------------------------------------------------------
    # Waiting
    # ------------------------------------------------------------------
    def wait_until(
        self,
        predicate: Callable[[], object],
        timeout: float = 20.0,
        interval: float = 0.25,
        message: str = "",
    ):
        deadline = time.time() + timeout
        while time.time() < deadline:
            try:
                value = predicate()
            except Exception:  # noqa: BLE001 - transient UIA errors
                value = None
            if value:
                return value
            time.sleep(interval)
        pytest.fail(message or f"condition was not met within {timeout:.0f}s")

    def wait_text(self, text: str, timeout: float = 20.0) -> None:
        self.wait_until(
            lambda: self.has_text(text),
            timeout=timeout,
            message=f"text {text!r} did not appear",
        )

    def wait_no_text(self, text: str, timeout: float = 20.0) -> None:
        self.wait_until(
            lambda: not self.has_text(text),
            timeout=timeout,
            message=f"text {text!r} did not disappear",
        )

    # ------------------------------------------------------------------
    # Input
    # ------------------------------------------------------------------
    def click_elem(self, elem, settle: float = 0.25) -> None:
        box = _overlap(elem.rectangle(), self.client_rect())
        if box is None:
            pytest.fail(
                f"element {elem.element_info.name!r} is outside the window"
            )
        x = (box[0] + box[2]) // 2
        y = (box[1] + box[3]) // 2
        self.focus()
        user32.SetCursorPos(x, y)
        time.sleep(0.06)
        user32.mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0)
        time.sleep(0.04)
        user32.mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0)
        time.sleep(settle)

    def click_name(
        self,
        name: str,
        control_type: str = "Button",
        timeout: float = 20.0,
    ) -> None:
        elem = self.wait_until(
            lambda: self.find(name, control_type),
            timeout=timeout,
            message=f"button {name!r} not found",
        )
        self.click_elem(elem)

    def navigate(self, label: str, subtitle: str | None = None) -> None:
        self.click_name(label)
        if subtitle:
            self.wait_text(subtitle, timeout=30)

    def scroll_at(self, x: int, y: int, ticks: int, settle: float = 0.15) -> None:
        user32.SetCursorPos(int(x), int(y))
        delta = -WHEEL_DELTA if ticks > 0 else WHEEL_DELTA
        for _ in range(abs(ticks)):
            user32.mouse_event(MOUSEEVENTF_WHEEL, 0, 0, delta, 0)
            time.sleep(0.05)
        time.sleep(settle)

    def scroll_until_visible(
        self,
        predicate: Callable[[], object],
        x: int,
        y: int,
        max_ticks: int = 40,
        direction: int = 1,
    ):
        for _ in range(max_ticks):
            elem = predicate()
            if elem is not None and self.visible(elem):
                return elem
            self.scroll_at(x, y, direction, settle=0.1)
        elem = predicate()
        return elem if elem is not None and self.visible(elem) else None

    # ------------------------------------------------------------------
    # Application specific helpers
    # ------------------------------------------------------------------
    def open_apps(self) -> None:
        self.navigate(
            "Uygulamalar",
            "Kurulu programları inceleyin, kaldırın ve geride kalanları temizleyin.",
        )

    def search(self, query: str) -> None:
        edit = self.wait_until(
            lambda: self.find("", control_type="Edit"),
            timeout=30,
            message="search box not found",
        )
        self.click_elem(edit)
        time.sleep(0.2)
        keyboard.send_keys("^a")
        keyboard.send_keys(query, with_spaces=True)
        time.sleep(0.4)

    def row_action(self, action: str = "Kaldır"):
        buttons = self.find_all(action)
        if not buttons:
            pytest.fail(f"no {action!r} button is visible")
        buttons.sort(key=lambda e: e.rectangle().top)
        return buttons[0]

    def modal_open(self) -> bool:
        return self.has_text("Onay gerekli") or self.has_text("Confirmation required")

    def modal_confirm(self, action: str = "Kaldır"):
        cancel = self.wait_until(
            lambda: self.find("Vazgeç") or self.find("Cancel"),
            timeout=15,
            message="confirmation dialog did not open",
        )
        cancel_rect = cancel.rectangle()
        cancel_y = (cancel_rect.top + cancel_rect.bottom) // 2
        candidates = []
        for elem in self.find_all(action):
            rect = elem.rectangle()
            center_y = (rect.top + rect.bottom) // 2
            if abs(center_y - cancel_y) <= 12 and rect.left >= cancel_rect.right:
                candidates.append(elem)
        if not candidates:
            pytest.fail(f"confirmation button {action!r} not found in dialog")
        candidates.sort(key=lambda e: e.rectangle().left)
        return candidates[0]

    def open_settings(self) -> None:
        if self.find("Ayarlar") is not None:
            self.navigate(
                "Ayarlar", "Silgi uygulama tercihleri ve güvenlik ayarları."
            )
            self.wait_text("Ayarlar yüklendi.", timeout=30)
        else:
            self.navigate(
                "Settings", "Silgi preferences and safety settings."
            )
            self.wait_text("Settings loaded.", timeout=30)


def wait_for_settings(data_dir: Path, key: str, expected, timeout: float = 20.0):
    end = time.time() + timeout
    while time.time() < end:
        if settings_value(data_dir, key) == expected:
            return True
        time.sleep(0.2)
    actual = settings_value(data_dir, key)
    pytest.fail(f"{key} was {actual!r}, expected {expected!r}")


def wait_for_history(data_dir: Path, app_name: str, timeout: float = 120.0) -> dict:
    end = time.time() + timeout
    while time.time() < end:
        for entry in read_history(data_dir):
            if entry.get("appName") == app_name:
                return entry
        time.sleep(0.5)
    pytest.fail(f"no history entry for {app_name!r} after {timeout:.0f}s")
