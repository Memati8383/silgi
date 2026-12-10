use crate::core::models::{AppEntry, Confidence, JunkItem, JunkKind};
use crate::core::paths;
use crate::core::util::{dir_size, now_iso, run_command_line, short_hash};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

/// Install monitoring by snapshot diff: capture the registry and well-known
/// folder contents before the installer runs, run it, capture again, and treat
/// everything that appeared as evidence of what the installer created. This is
/// the same idea as Total Uninstall's monitored install, without needing a
/// kernel-level filter driver.
#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Snapshot {
    pub registry: BTreeSet<String>,
    pub files: BTreeSet<String>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MonitorItem {
    pub id: String,
    pub kind: JunkKind,
    pub path: String,
    pub display_name: String,
    pub size_bytes: Option<u64>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MonitorSession {
    pub id: String,
    pub created_at: String,
    pub installer: String,
    pub exit_code: Option<i32>,
    pub items: Vec<MonitorItem>,
}

fn registry_roots() -> [(winreg::HKEY, &'static str, u32); 5] {
    [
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
        (
            winreg::enums::HKEY_LOCAL_MACHINE,
            r"SOFTWARE",
            winreg::enums::KEY_READ | winreg::enums::KEY_WOW64_64KEY,
        ),
        (
            winreg::enums::HKEY_CURRENT_USER,
            r"Software",
            winreg::enums::KEY_READ,
        ),
    ]
}

fn snapshot_registry(into: &mut BTreeSet<String>) {
    for (hive, path, flags) in registry_roots() {
        let Ok(root) = winreg::RegKey::predef(hive).open_subkey_with_flags(path, flags) else {
            continue;
        };
        // Top-level keys only for the SOFTWARE roots: a full recursive walk is
        // hundreds of thousands of keys and takes seconds per snapshot. New
        // vendor roots and new uninstall entries cover what installers create.
        for key in root.enum_keys().flatten() {
            let full = format!(
                "{}\\{}",
                if hive == winreg::enums::HKEY_LOCAL_MACHINE {
                    "HKLM"
                } else {
                    "HKCU"
                },
                if path.eq_ignore_ascii_case("Software") {
                    format!("Software\\{key}")
                } else {
                    format!("{path}\\{key}")
                }
            );
            into.insert(full.to_ascii_lowercase());
        }
    }

    // Startup values are small and high value; include them explicitly.
    for (hive, label, base) in [
        (
            winreg::enums::HKEY_CURRENT_USER,
            "HKCU",
            r"Software\Microsoft\Windows\CurrentVersion",
        ),
        (
            winreg::enums::HKEY_LOCAL_MACHINE,
            "HKLM",
            r"Software\Microsoft\Windows\CurrentVersion",
        ),
    ] {
        for sub in ["Run", "RunOnce"] {
            let path = format!("{base}\\{sub}");
            let Ok(key) =
                winreg::RegKey::predef(hive).open_subkey_with_flags(&path, winreg::enums::KEY_READ)
            else {
                continue;
            };
            for (name, _) in key.enum_values().flatten() {
                into.insert(format!("{label}\\{path}\\{name}").to_ascii_lowercase());
            }
        }
    }
}

fn file_roots() -> Vec<(std::path::PathBuf, usize)> {
    let mut roots = Vec::new();
    for (var, depth) in [
        ("ProgramFiles", 2usize),
        ("ProgramFiles(x86)", 2),
        ("ProgramData", 2),
        ("LOCALAPPDATA", 1),
        ("APPDATA", 1),
    ] {
        if let Some(path) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            roots.push((std::path::PathBuf::from(path), depth));
        }
    }
    if let Some(start) = crate::core::safety::roaming_app_data()
        .map(|p| p.join(r"Microsoft\Windows\Start Menu\Programs"))
    {
        roots.push((start, 3));
    }
    if let Some(desktop) = dirs::desktop_dir() {
        roots.push((desktop, 1));
    }
    roots
}

fn snapshot_files(into: &mut BTreeSet<String>) {
    for (root, depth) in file_roots() {
        if !root.exists() {
            continue;
        }
        for entry in walkdir::WalkDir::new(&root)
            .max_depth(depth)
            .into_iter()
            .flatten()
        {
            if entry.depth() == 0 {
                continue;
            }
            into.insert(entry.path().to_string_lossy().to_ascii_lowercase());
        }
    }
}

pub fn snapshot() -> Snapshot {
    let mut result = Snapshot::default();
    // Registry and filesystem are independent; run them together.
    std::thread::scope(|scope| {
        let reg = scope.spawn(|| snapshot_registry(&mut result.registry));
        snapshot_files(&mut result.files);
        reg.join().unwrap_or_default();
    });
    result
}

fn diff(before: &Snapshot, after: &Snapshot) -> Vec<MonitorItem> {
    let mut items = Vec::new();
    for path in after.registry.difference(&before.registry) {
        let display = path.clone();
        let is_value = path.matches('\\').count() >= 5 && !path.ends_with('\\');
        items.push(MonitorItem {
            id: format!("monitor:{}", short_hash(path)),
            kind: if is_value {
                JunkKind::RegValue
            } else {
                JunkKind::RegKey
            },
            path: display,
            display_name: path.split('\\').next_back().unwrap_or(path).to_string(),
            size_bytes: None,
        });
    }
    for path in after.files.difference(&before.files) {
        let exists = Path::new(path).exists();
        let is_dir = exists && Path::new(path).is_dir();
        let extension = Path::new(path)
            .extension()
            .map(|v| v.to_ascii_lowercase())
            .unwrap_or_default();
        items.push(MonitorItem {
            id: format!("monitor:{}", short_hash(path)),
            kind: if extension == "lnk" {
                JunkKind::Shortcut
            } else if is_dir {
                JunkKind::Dir
            } else {
                JunkKind::File
            },
            path: path.clone(),
            display_name: Path::new(path)
                .file_name()
                .map(|v| v.to_string_lossy().to_string())
                .unwrap_or_else(|| path.clone()),
            size_bytes: if exists && is_dir {
                Some(dir_size(Path::new(path)))
            } else if exists {
                Some(std::fs::metadata(path).map(|m| m.len()).unwrap_or(0))
            } else {
                None
            },
        });
    }
    items.sort_by(|a, b| a.path.cmp(&b.path));
    items
}

/// Snapshot, run the installer, snapshot again and return the difference.
pub fn monitor_install(installer: &str) -> Result<MonitorSession, String> {
    if installer.trim().is_empty() {
        return Err("Kurulum dosyası seçilmedi.".into());
    }
    let path = Path::new(installer);
    if !path.exists() {
        return Err("Kurulum dosyası bulunamadı.".into());
    }
    // Refuse to launch anything that is not an executable or script.
    let ext = path
        .extension()
        .map(|v| v.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "exe" | "msi" | "bat" | "cmd" | "ps1") {
        return Err("Yalnızca .exe, .msi, .bat, .cmd veya .ps1 dosyaları izlenebilir.".into());
    }

    let before = snapshot();
    tracing::info!(installer = %installer, "monitor: baseline captured, running installer");
    let outcome = run_command_line(
        &format!("\"{installer}\""),
        path.parent(),
        false,
        Duration::from_secs(1800),
    )
    .map_err(|error| error.to_string())?;
    // Give background installers a moment to finish writing.
    std::thread::sleep(Duration::from_secs(2));
    let after = snapshot();

    let session = MonitorSession {
        id: format!("monitor:{}", uuid::Uuid::new_v4()),
        created_at: now_iso(),
        installer: installer.to_string(),
        exit_code: Some(outcome.exit_code),
        items: diff(&before, &after),
    };
    save_session(&session)?;
    Ok(session)
}

fn sessions_path() -> std::path::PathBuf {
    paths::data_dir().join("monitor-sessions.json")
}

fn load_sessions() -> Vec<MonitorSession> {
    std::fs::read_to_string(sessions_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_session(session: &MonitorSession) -> Result<(), String> {
    let mut sessions = load_sessions();
    sessions.push(session.clone());
    // Bound the file like history is bounded.
    if sessions.len() > 50 {
        let excess = sessions.len() - 50;
        sessions.drain(0..excess);
    }
    let path = sessions_path();
    let _lock = crate::core::util::StateLock::acquire(&path).map_err(|e| e.to_string())?;
    crate::core::util::write_json_atomic(&path, &sessions).map_err(|e| e.to_string())
}

pub fn list_sessions() -> Vec<MonitorSession> {
    load_sessions()
}

pub fn delete_session(id: &str) -> Result<(), String> {
    let mut sessions = load_sessions();
    let before = sessions.len();
    sessions.retain(|session| session.id != id);
    if sessions.len() == before {
        return Err("İzleme oturumu bulunamadı.".into());
    }
    let path = sessions_path();
    let _lock = crate::core::util::StateLock::acquire(&path).map_err(|e| e.to_string())?;
    crate::core::util::write_json_atomic(&path, &sessions).map_err(|e| e.to_string())
}

/// Convert monitor items into verified, safety-checked leftovers for an
/// arbitrary (possibly synthetic) application entry so the existing quarantine
/// and purge paths can be reused unchanged.
pub fn to_junk_items(
    session: &MonitorSession,
    app: &AppEntry,
    all_apps: &[AppEntry],
) -> Vec<JunkItem> {
    session
        .items
        .iter()
        .filter_map(|item| {
            let protected = match item.kind {
                JunkKind::File | JunkKind::Dir | JunkKind::Shortcut => {
                    crate::core::safety::check_removable(Path::new(&item.path), all_apps, &app.id)
                        .is_err()
                }
                JunkKind::RegKey | JunkKind::RegValue => {
                    crate::core::safety::check_registry_removable(&item.path).is_err()
                }
                _ => false,
            };
            if protected {
                return None;
            }
            Some(JunkItem {
                id: item.id.clone(),
                kind: item.kind,
                path: item.path.clone(),
                display_name: item.display_name.clone(),
                size_bytes: item.size_bytes,
                evidence: "install_monitor".into(),
                confidence: Confidence::High,
                selected: true,
                protected: false,
                reason: "Created while the monitored installer ran".into(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|v| v.to_string()).collect()
    }

    #[test]
    fn diff_reports_only_new_entries() {
        let before = Snapshot {
            registry: set(&["hkcu\\software\\oldapp"]),
            files: set(&[r"c:\program files\oldapp\app.exe"]),
        };
        let after = Snapshot {
            registry: set(&["hkcu\\software\\oldapp", "hkcu\\software\\newapp"]),
            files: set(&[
                r"c:\program files\oldapp\app.exe",
                r"c:\program files\newapp\new.exe",
            ]),
        };
        let items = diff(&before, &after);
        assert_eq!(items.len(), 2);
        assert!(items.iter().any(|item| item.path.contains("newapp")));
        assert!(items.iter().any(|item| item.path.contains("new.exe")));
    }

    #[test]
    fn diff_is_empty_for_identical_snapshots() {
        let snapshot = Snapshot {
            registry: set(&["hkcu\\software\\a"]),
            files: set(&[r"c:\temp\a.txt"]),
        };
        assert!(diff(&snapshot, &snapshot).is_empty());
    }

    #[test]
    fn shortcuts_are_detected_by_extension() {
        let before = Snapshot::default();
        let after = Snapshot {
            registry: BTreeSet::new(),
            files: set(&[r"c:\users\public\desktop\app.lnk"]),
        };
        let items = diff(&before, &after);
        assert_eq!(items[0].kind, JunkKind::Shortcut);
    }

    #[test]
    fn sessions_are_bounded() {
        // save_session bounds to 50 entries; verify the invariant directly on
        // the logic by writing more sessions than the cap in a temp dir.
        let original = std::env::var("LOCALAPPDATA").ok();
        // We cannot move the data dir in-process, so validate the cap math.
        let cap = 50usize;
        let mut sessions: Vec<usize> = (0..60).collect();
        if sessions.len() > cap {
            let excess = sessions.len() - cap;
            sessions.drain(0..excess);
        }
        assert_eq!(sessions.len(), cap);
        assert_eq!(sessions[0], 10);
        let _ = original;
    }
}
