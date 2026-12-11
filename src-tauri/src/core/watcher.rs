//! Real-time install monitoring.
//!
//! Unlike [`crate::core::monitor`], which snapshots the system around a manual
//! "run this installer" session, this watcher keeps a lightweight baseline
//! while Silgi is open and reports what changed:
//!
//! * a new `…\CurrentVersion\Uninstall` key appears → a program was installed
//! * an uninstall key disappears → a program was removed
//! * a new top-level folder appears in Program Files/ProgramData → an installer
//!   dropped files there (also catches portable installs without a registry key)
//!
//! The registry is polled every five seconds; that is cheap (a few hundred key
//! reads) and avoids a kernel filter driver. Events are kept in memory and in
//! `watch-events.json` so they survive a restart.

use crate::core::models::AppSource;
use crate::core::paths;
use crate::core::util::{now_iso, short_hash, write_json_atomic};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, Once};
use std::time::{Duration, SystemTime};

const POLL_INTERVAL: Duration = Duration::from_secs(5);
const IDLE_INTERVAL: Duration = Duration::from_secs(30);
const MAX_EVENTS: usize = 200;
const NEW_FOLDER_WINDOW_SECS: u64 = 60 * 30;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WatchKind {
    Installed,
    Removed,
    Folder,
}

impl WatchKind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::Removed => "removed",
            Self::Folder => "folder",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WatchEvent {
    pub id: String,
    pub kind: WatchKind,
    pub name: String,
    /// Registry path or filesystem path that changed.
    pub path: String,
    pub source: String,
    pub at: String,
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    /// Uninstall key path → display name.
    registry: BTreeMap<String, String>,
    /// Folder path → display name.
    folders: BTreeMap<String, String>,
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static STARTED: Once = Once::new();
static EVENTS: Mutex<Vec<WatchEvent>> = Mutex::new(Vec::new());
static WAKE_LOCK: Mutex<bool> = Mutex::new(false);
static WAKE: Condvar = Condvar::new();

fn events_path() -> std::path::PathBuf {
    paths::data_dir().join("watch-events.json")
}

fn load_events() -> Vec<WatchEvent> {
    std::fs::read_to_string(events_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_events(events: &[WatchEvent]) {
    let _ = write_json_atomic(&events_path(), &events);
}

fn uninstall_roots() -> Vec<(winreg::HKEY, &'static str, u32)> {
    vec![
        (
            winreg::enums::HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            winreg::enums::KEY_READ | winreg::enums::KEY_WOW64_64KEY,
        ),
        (
            winreg::enums::HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
            winreg::enums::KEY_READ | winreg::enums::KEY_WOW64_64KEY,
        ),
        (
            winreg::enums::HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
            winreg::enums::KEY_READ,
        ),
    ]
}

fn registry_snapshot(into: &mut BTreeMap<String, String>) {
    for (hive, path, flags) in uninstall_roots() {
        let Ok(key) = winreg::RegKey::predef(hive).open_subkey_with_flags(path, flags) else {
            continue;
        };
        for subkey in key.enum_keys().flatten() {
            let Ok(entry) = key.open_subkey_with_flags(&subkey, flags) else {
                continue;
            };
            let Ok(name) = entry.get_value::<String, _>("DisplayName") else {
                continue;
            };
            if name.trim().is_empty() {
                continue;
            }
            into.insert(format!("{path}\\{subkey}"), name);
        }
    }
}

fn folder_roots() -> Vec<std::path::PathBuf> {
    let mut roots = Vec::new();
    if let Some(pf) = crate::core::safety::program_files() {
        roots.push(pf);
        if let Some(x86) = crate::core::safety::program_files_x86()
            && x86 != roots[0]
        {
            roots.push(x86);
        }
    }
    if let Some(pd) = crate::core::safety::program_data() {
        roots.push(pd);
    }
    if let Some(local) = crate::core::safety::local_app_data() {
        roots.push(local.join("Programs"));
    }
    roots
}

fn is_noise(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    name.starts_with('.')
        || name.starts_with('$')
        || matches!(
            lower.as_str(),
            "microsoft"
                | "windows"
                | "windowsapps"
                | "common files"
                | "modifiablewindowsapps"
                | "package cache"
                | "temp"
                | "packages"
                | "intel"
                | "nvidia"
                | "amd"
                | "dell"
                | "hp"
                | "google"
                | "mozilla"
                | "adobe"
        )
}

fn folder_snapshot(into: &mut BTreeMap<String, String>) {
    let now = SystemTime::now();
    for root in folder_roots() {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if is_noise(&name) {
                continue;
            }
            // Only treat folders whose timestamp is recent as possible new
            // installs. Without this a long-running session would report every
            // directory it noticed for the first time (for example after a
            // drive reconnected) as new.
            let fresh = entry
                .metadata()
                .ok()
                .and_then(|meta| meta.modified().ok())
                .and_then(|modified| now.duration_since(modified).ok())
                .map(|age| age.as_secs() <= NEW_FOLDER_WINDOW_SECS)
                .unwrap_or(false);
            if fresh {
                into.insert(entry.path().to_string_lossy().to_string(), name);
            }
        }
    }
}

fn snapshot() -> Snapshot {
    let mut snap = Snapshot::default();
    registry_snapshot(&mut snap.registry);
    folder_snapshot(&mut snap.folders);
    snap
}

fn event(kind: WatchKind, name: &str, path: &str, source: &str) -> WatchEvent {
    WatchEvent {
        id: format!(
            "watch:{}",
            short_hash(&format!("{}|{}|{}", kind.key(), path, now_iso()))
        ),
        kind,
        name: name.to_string(),
        path: path.to_string(),
        source: source.to_string(),
        at: now_iso(),
    }
}

/// Compare two snapshots. Pure so the behavior is unit-testable.
fn diff(prev: &Snapshot, next: &Snapshot) -> Vec<WatchEvent> {
    let mut events = Vec::new();
    for (path, name) in &next.registry {
        if !prev.registry.contains_key(path) {
            events.push(event(WatchKind::Installed, name, path, "registry"));
        }
    }
    for (path, name) in &prev.registry {
        if !next.registry.contains_key(path) {
            events.push(event(WatchKind::Removed, name, path, "registry"));
        }
    }
    for (path, name) in &next.folders {
        if !prev.folders.contains_key(path) {
            events.push(event(WatchKind::Folder, name, path, "folder"));
        }
    }
    events
}

fn push(events: Vec<WatchEvent>) {
    if events.is_empty() {
        return;
    }
    let mut stored = EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    // Newest first and bounded.
    for event in events.into_iter().rev() {
        stored.insert(0, event);
    }
    stored.truncate(MAX_EVENTS);
    save_events(&stored);
}

fn run_loop() {
    let mut prev = snapshot();
    let mut enabled = ENABLED.load(Ordering::SeqCst);
    loop {
        {
            let guard = WAKE_LOCK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let timeout = if enabled {
                POLL_INTERVAL
            } else {
                IDLE_INTERVAL
            };
            let _ = WAKE.wait_timeout(guard, timeout);
        }
        let now_enabled = ENABLED.load(Ordering::SeqCst);
        if now_enabled != enabled {
            enabled = now_enabled;
            // Re-baseline so toggling the feature never replays old changes.
            prev = snapshot();
            continue;
        }
        if !enabled {
            prev = snapshot();
            continue;
        }
        let next = snapshot();
        let new_events = diff(&prev, &next);
        prev = next;
        push(new_events);
    }
}

/// Start the polling thread once. Safe to call on every settings change.
pub fn start() {
    STARTED.call_once(|| {
        let stored = load_events();
        if let Ok(mut events) = EVENTS.lock() {
            *events = stored;
        }
        std::thread::Builder::new()
            .name("silgi-watcher".into())
            .spawn(run_loop)
            .ok();
    });
}

pub fn set_enabled(enabled: bool) {
    start();
    ENABLED.store(enabled, Ordering::SeqCst);
    WAKE.notify_all();
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::SeqCst)
}

/// Most recent events, newest first.
pub fn recent(limit: usize) -> Vec<WatchEvent> {
    let events = EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    events.iter().take(limit).cloned().collect()
}

pub fn count() -> usize {
    EVENTS.lock().map(|events| events.len()).unwrap_or(0)
}

pub fn clear() {
    if let Ok(mut events) = EVENTS.lock() {
        events.clear();
    }
    save_events(&[]);
}

/// AppEntry-shaped helper: the watcher rows in the UI reuse the generic row
/// model, so convert a registry event into the same source label.
pub fn event_source_label(event: &WatchEvent) -> AppSource {
    if event.source == "folder" {
        AppSource::Portable
    } else {
        AppSource::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(reg: &[(&str, &str)], folders: &[(&str, &str)]) -> Snapshot {
        Snapshot {
            registry: reg
                .iter()
                .map(|(path, name)| ((*path).to_string(), (*name).to_string()))
                .collect(),
            folders: folders
                .iter()
                .map(|(path, name)| ((*path).to_string(), (*name).to_string()))
                .collect(),
        }
    }

    #[test]
    fn diff_reports_new_and_removed_registry_keys() {
        let before = snap(&[("a", "Old App")], &[]);
        let after = snap(&[("b", "New App")], &[]);
        let events = diff(&before, &after);
        assert!(
            events
                .iter()
                .any(|e| e.kind == WatchKind::Installed && e.name == "New App")
        );
        assert!(
            events
                .iter()
                .any(|e| e.kind == WatchKind::Removed && e.name == "Old App")
        );
    }

    #[test]
    fn diff_reports_new_folders() {
        let before = snap(&[], &[]);
        let after = snap(&[], &[("C:\\Program Files\\New", "New")]);
        let events = diff(&before, &after);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, WatchKind::Folder);
        assert_eq!(events[0].source, "folder");
    }

    #[test]
    fn identical_snapshots_produce_nothing() {
        let before = snap(&[("a", "A")], &[("f", "F")]);
        assert!(diff(&before, &before).is_empty());
    }

    #[test]
    fn noise_filter_skips_system_folders() {
        assert!(is_noise("Microsoft"));
        assert!(is_noise("WindowsApps"));
        assert!(is_noise(".cache"));
        assert!(!is_noise("Discord"));
        assert!(!is_noise("Visual Studio Code"));
    }
}
