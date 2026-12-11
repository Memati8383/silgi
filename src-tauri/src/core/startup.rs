use crate::core::models::{StartupEntry, StartupKind};
use crate::core::paths;
use crate::core::util::short_hash;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use winreg::RegKey;
use winreg::enums::*;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct DisabledStartup {
    id: String,
    key: String,
    name: String,
    value: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct DisabledService {
    id: String,
    name: String,
    /// Original "Start" value: auto, delayed-auto, demand or disabled.
    mode: String,
}

fn read_disabled_services() -> Vec<DisabledService> {
    std::fs::read_to_string(paths::disabled_services_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn write_disabled_services(items: &[DisabledService]) -> Result<()> {
    crate::core::util::write_json_atomic(&paths::disabled_services_path(), &items)
}

/// Read the service start mode straight from the registry: `sc qc` output is
/// localized, the `Start` DWORD is not. 2 = auto, 3 = demand, 4 = disabled;
/// `DelayedAutostart` distinguishes delayed auto from plain auto.
fn service_start_mode(name: &str) -> String {
    let path = format!(r"SYSTEM\CurrentControlSet\Services\{name}");
    let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(path, KEY_READ) else {
        return "demand".into();
    };
    let start: u32 = key.get_value("Start").unwrap_or(3);
    let delayed: u32 = key.get_value("DelayedAutostart").unwrap_or(0);
    match start {
        2 if delayed == 1 => "delayed-auto".into(),
        2 => "auto".into(),
        4 => "disabled".into(),
        _ => "demand".into(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawService {
    name: String,
    display_name: Option<String>,
    path_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawTask {
    task_name: String,
    task_path: Option<String>,
    state: Option<String>,
}

fn read_disabled() -> Vec<DisabledStartup> {
    std::fs::read_to_string(paths::disabled_startup_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn write_disabled(items: &[DisabledStartup]) -> Result<()> {
    crate::core::util::write_json_atomic(&paths::disabled_startup_path(), &items)
}

fn open_registry(key: &str) -> Option<RegKey> {
    let (hive, rest) = key.split_once('\\')?;
    let root = match hive {
        "HKCU" => RegKey::predef(HKEY_CURRENT_USER),
        "HKLM" => RegKey::predef(HKEY_LOCAL_MACHINE),
        _ => return None,
    };
    root.open_subkey_with_flags(rest, KEY_READ | KEY_WRITE | KEY_WOW64_64KEY)
        .ok()
}

fn startup_approved_key_for_run(key: &str) -> Option<&'static str> {
    if key.eq_ignore_ascii_case(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run") {
        Some(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run")
    } else if key.eq_ignore_ascii_case(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run") {
        Some(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run")
    } else if key
        .eq_ignore_ascii_case(r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run")
    {
        Some(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32")
    } else {
        None
    }
}

fn is_startup_approved(approved_key: Option<&str>, name: &str) -> bool {
    let Some(approved_key) = approved_key else {
        return true;
    };
    let Some(root) = open_registry(approved_key) else {
        return true;
    };
    let Ok(raw) = root.get_raw_value(name) else {
        return true;
    };
    // Windows Task Manager / Settings writes REG_BINARY where bit 0 of byte 0
    // is 1 when disabled (e.g. 0x03, 0x07) and 0 when enabled (e.g. 0x02, 0x06).
    raw.bytes.first().is_none_or(|&b| (b & 1) == 0)
}

fn read_run_key(
    key: &str,
    location: &str,
    disabled: &[DisabledStartup],
    out: &mut Vec<StartupEntry>,
) {
    let Some(root) = open_registry(key) else {
        return;
    };
    let approved_key = startup_approved_key_for_run(key);
    for (name, _) in root.enum_values().flatten() {
        let Ok(value) = root.get_value::<String, _>(&name) else {
            continue;
        };
        if value.trim().is_empty() {
            continue;
        }
        let id = format!("startup:reg:{key}#{name}");
        let enabled =
            !disabled.iter().any(|item| item.id == id) && is_startup_approved(approved_key, &name);
        out.push(StartupEntry {
            id,
            name: name.clone(),
            command: value,
            location: location.to_string(),
            kind: StartupKind::Registry,
            enabled,
            can_toggle: true,
            publisher: None,
        });
    }
}

fn scan_registry(out: &mut Vec<StartupEntry>, disabled: &[DisabledStartup]) {
    let locations = [
        (
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "HKCU Run",
        ),
        (
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\RunOnce",
            "HKCU RunOnce",
        ),
        (
            r"HKLM\Software\Microsoft\Windows\CurrentVersion\Run",
            "HKLM Run",
        ),
        (
            r"HKLM\Software\Microsoft\Windows\CurrentVersion\RunOnce",
            "HKLM RunOnce",
        ),
        (
            r"HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
            "HKLM Run (32-bit)",
        ),
        (
            r"HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\RunOnce",
            "HKLM RunOnce (32-bit)",
        ),
    ];
    for (key, label) in locations {
        read_run_key(key, label, disabled, out);
    }
}

fn scan_folders(out: &mut Vec<StartupEntry>) {
    let folders = [
        (
            crate::core::safety::roaming_app_data()
                .map(|p| p.join(r"Microsoft\Windows\Start Menu\Programs\Startup")),
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder",
        ),
        (
            crate::core::safety::program_data()
                .map(|p| p.join(r"Microsoft\Windows\Start Menu\Programs\Startup")),
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder",
        ),
    ];
    for (folder, approved_key) in folders {
        let Some(folder) = folder else {
            continue;
        };
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let enabled = is_startup_approved(Some(approved_key), &name);
            out.push(StartupEntry {
                id: format!("startup:folder:{}", short_hash(&path.to_string_lossy())),
                name,
                command: path.to_string_lossy().to_string(),
                location: folder.to_string_lossy().to_string(),
                kind: StartupKind::Folder,
                enabled,
                can_toggle: false,
                publisher: None,
            });
        }
    }
}

fn scan_services(out: &mut Vec<StartupEntry>) {
    let script = r#"@(Get-CimInstance Win32_Service | Where-Object { $_.StartMode -eq 'Auto' -and $_.PathName -notlike '*\Windows\*' } | Select-Object Name,DisplayName,PathName,StartMode) | ConvertTo-Json -Compress"#;
    let Ok(services) = crate::core::util::powershell_json::<Vec<RawService>>(script) else {
        return;
    };
    for service in services {
        let path = service.path_name.unwrap_or_default();
        out.push(StartupEntry {
            id: format!("startup:service:{}", service.name),
            name: service.display_name.unwrap_or(service.name.clone()),
            command: path,
            location: "Windows service".into(),
            kind: StartupKind::Service,
            enabled: true,
            can_toggle: true,
            publisher: None,
        });
    }
}

fn scan_tasks(out: &mut Vec<StartupEntry>) {
    let script = r#"@(Get-ScheduledTask | Where-Object { $_.TaskPath -notlike '\Microsoft\*' -and $_.TaskPath -notlike '\Windows\*' } | Select-Object TaskName,TaskPath,State) | ConvertTo-Json -Compress"#;
    let Ok(tasks) = crate::core::util::powershell_json::<Vec<RawTask>>(script) else {
        return;
    };
    for task in tasks {
        let location = task.task_path.clone().unwrap_or_else(|| "\\".into());
        let path = format!("{}{}", location, task.task_name);
        let enabled = task
            .state
            .as_deref()
            .map(|state| !state.eq_ignore_ascii_case("Disabled"))
            .unwrap_or(true);
        out.push(StartupEntry {
            id: format!("startup:task:{path}"),
            name: task.task_name,
            command: path,
            location,
            kind: StartupKind::Task,
            enabled,
            can_toggle: true,
            publisher: None,
        });
    }
}

pub fn list_startup() -> Vec<StartupEntry> {
    let disabled = read_disabled();
    let (mut out, services, tasks) = std::thread::scope(|scope| {
        let services = scope.spawn(|| {
            let mut entries = Vec::new();
            scan_services(&mut entries);
            entries
        });
        let tasks = scope.spawn(|| {
            let mut entries = Vec::new();
            scan_tasks(&mut entries);
            entries
        });

        let mut entries = Vec::new();
        scan_registry(&mut entries, &disabled);
        scan_folders(&mut entries);

        (
            entries,
            services.join().unwrap_or_default(),
            tasks.join().unwrap_or_default(),
        )
    });
    out.extend(services);
    out.extend(tasks);
    out.sort_by(|a, b| {
        let rank = |kind: StartupKind| match kind {
            StartupKind::Registry => 0,
            StartupKind::Folder => 1,
            StartupKind::Service => 2,
            StartupKind::Task => 3,
        };
        rank(a.kind).cmp(&rank(b.kind)).then_with(|| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        })
    });
    out
}

pub fn toggle_startup(id: &str, enabled: bool) -> Result<()> {
    if let Some(rest) = id.strip_prefix("startup:reg:") {
        let Some((key, name)) = rest.split_once('#') else {
            anyhow::bail!("invalid startup id");
        };
        if enabled {
            let mut disabled = read_disabled();
            let Some(index) = disabled.iter().position(|item| item.id == id) else {
                return Ok(());
            };
            let item = disabled.remove(index);
            let Some(root) = open_registry(&item.key) else {
                anyhow::bail!("startup registry key is no longer available");
            };
            root.set_value(&item.name, &item.value)?;
            write_disabled(&disabled)?;
        } else {
            let Some(root) = open_registry(key) else {
                anyhow::bail!("startup registry key is no longer available");
            };
            let value: String = root.get_value(name)?;
            let mut disabled = read_disabled();
            disabled.retain(|item| item.id != id);
            disabled.push(DisabledStartup {
                id: id.to_string(),
                key: key.to_string(),
                name: name.to_string(),
                value,
            });
            // Persist the backup first: if this write fails, the registry value
            // must still exist. Deleting first made a disk-full/crash lose the
            // startup entry permanently.
            write_disabled(&disabled)?;
            root.delete_value(name)?;
        }
        return Ok(());
    }

    if let Some(name) = id.strip_prefix("startup:service:") {
        if enabled {
            // Restore the mode the service had before Silgi disabled it.
            // Always using `auto` silently promoted manual services to
            // automatic (and lost the delayed-auto flag).
            let mut disabled = read_disabled_services();
            let mode = disabled
                .iter()
                .find(|item| item.name.eq_ignore_ascii_case(name))
                .map(|item| item.mode.clone())
                .unwrap_or_else(|| "demand".into());
            let (code, output) =
                crate::core::util::run_capture_code("sc.exe", &["config", name, "start=", &mode])?;
            if code != 0 {
                anyhow::bail!("{code}: {}", output.trim());
            }
            disabled.retain(|item| !item.name.eq_ignore_ascii_case(name));
            write_disabled_services(&disabled)?;
        } else {
            let mode = service_start_mode(name);
            if mode == "disabled" {
                return Ok(());
            }
            // Persist the backup before disabling: a crash between the two
            // must not lose the original start mode.
            let mut disabled = read_disabled_services();
            disabled.retain(|item| !item.name.eq_ignore_ascii_case(name));
            disabled.push(DisabledService {
                id: id.to_string(),
                name: name.to_string(),
                mode,
            });
            write_disabled_services(&disabled)?;
            let (code, output) = crate::core::util::run_capture_code(
                "sc.exe",
                &["config", name, "start=", "disabled"],
            )?;
            if code != 0 {
                anyhow::bail!("{code}: {}", output.trim());
            }
        }
        return Ok(());
    }

    if let Some(path) = id.strip_prefix("startup:task:") {
        let flag = if enabled { "/ENABLE" } else { "/DISABLE" };
        let (code, output) =
            crate::core::util::run_capture_code("schtasks.exe", &["/Change", "/TN", path, flag])?;
        if code != 0 {
            anyhow::bail!("{code}: {}", output.trim());
        }
        return Ok(());
    }

    anyhow::bail!("this startup entry cannot be toggled")
}

pub fn open_folder(path: &str) {
    let target = Path::new(path);
    let folder = if target.is_dir() {
        target.to_path_buf()
    } else {
        target.parent().map(|p| p.to_path_buf()).unwrap_or_default()
    };
    if folder.as_os_str().is_empty() {
        return;
    }
    let _ = std::process::Command::new("explorer.exe")
        .arg(&folder)
        .spawn();
}

#[allow(dead_code)]
fn exe_from_command(command: &str) -> Option<PathBuf> {
    let trimmed = command.trim().trim_matches('"');
    let first = trimmed.split('"').next().unwrap_or(trimmed);
    let path = PathBuf::from(first);
    path.exists().then_some(path)
}
