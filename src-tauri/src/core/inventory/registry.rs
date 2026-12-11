use crate::core::models::{AppEntry, AppSource, InstallerKind};
use crate::core::safety;
use crate::core::util::short_hash;
use regex::Regex;
use std::path::Path;
use winreg::RegKey;
use winreg::enums::*;

struct RegistryView {
    hive: RegKey,
    hive_label: &'static str,
    path: &'static str,
    source: AppSource,
    is_64: bool,
}

fn views() -> Vec<RegistryView> {
    vec![
        RegistryView {
            hive: RegKey::predef(HKEY_LOCAL_MACHINE),
            hive_label: "HKLM",
            path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            source: AppSource::Registry64,
            is_64: true,
        },
        RegistryView {
            hive: RegKey::predef(HKEY_LOCAL_MACHINE),
            hive_label: "HKLM",
            path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            source: AppSource::Registry32,
            is_64: false,
        },
        RegistryView {
            hive: RegKey::predef(HKEY_CURRENT_USER),
            hive_label: "HKCU",
            path: r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
            source: AppSource::RegistryUser,
            is_64: true,
        },
    ]
}

fn read_string(key: &RegKey, name: &str) -> Option<String> {
    key.get_value::<String, _>(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn read_u32(key: &RegKey, name: &str) -> Option<u32> {
    if let Ok(value) = key.get_value::<u32, _>(name) {
        return Some(value);
    }
    read_string(key, name).and_then(|v| v.parse::<u32>().ok())
}

fn install_date(raw: Option<String>) -> Option<String> {
    let raw = raw?;
    let raw = raw.trim();
    if let Some(prefix) = raw.get(..8)
        && prefix.chars().all(|c| c.is_ascii_digit())
    {
        return Some(format!(
            "{}-{}-{}",
            &prefix[..4],
            &prefix[4..6],
            &prefix[6..8]
        ));
    }
    raw.get(..10).map(|v| v.to_string())
}

fn guid_from(text: &str) -> Option<String> {
    let re = Regex::new(
        r"\{[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}\}",
    )
    .ok()?;
    re.find(text).map(|m| m.as_str().to_uppercase())
}

fn detect_installer(
    uninstall: Option<&str>,
    quiet: Option<&str>,
    windows_installer: bool,
    display_icon: Option<&str>,
) -> InstallerKind {
    if windows_installer {
        return InstallerKind::Msi;
    }
    let combined = format!(
        "{} {} {}",
        uninstall.unwrap_or_default(),
        quiet.unwrap_or_default(),
        display_icon.unwrap_or_default()
    )
    .to_ascii_lowercase();
    if combined.contains("msiexec") {
        InstallerKind::Msi
    } else if combined.contains("nsis") || combined.contains("uninstall.exe") {
        // NSIS uses ``uninstall.exe``; this must be checked before the Inno
        // branch because ``uninstall.exe`` also contains the ``unins`` prefix.
        InstallerKind::Nsis
    } else if combined.contains("inno setup") || combined.contains("unins") {
        InstallerKind::Inno
    } else if combined.contains("installshield") {
        InstallerKind::InstallShield
    } else if combined.contains("squirrel")
        || combined.contains("app-") && combined.contains("update.exe")
    {
        InstallerKind::Squirrel
    } else {
        InstallerKind::Unknown
    }
}

pub fn read_registry_apps() -> Vec<AppEntry> {
    let mut result = Vec::new();
    for view in views() {
        let flags = if view.is_64 {
            KEY_READ | KEY_WOW64_64KEY
        } else {
            KEY_READ | KEY_WOW64_32KEY
        };
        let Ok(root) = view.hive.open_subkey_with_flags(view.path, flags) else {
            continue;
        };
        for name in root.enum_keys().flatten() {
            let Ok(key) = root.open_subkey_with_flags(&name, flags) else {
                continue;
            };
            let display_name = read_string(&key, "DisplayName");
            let Some(display_name) = display_name else {
                continue;
            };

            let system_component = read_u32(&key, "SystemComponent").unwrap_or(0) == 1;
            let no_remove = read_u32(&key, "NoRemove").unwrap_or(0) == 1;
            let parent_key = read_string(&key, "ParentKeyName");
            let release_type = read_string(&key, "ReleaseType");
            let is_update = release_type
                .as_deref()
                .map(|v| {
                    let v = v.to_ascii_lowercase();
                    v.contains("update") || v.contains("hotfix")
                })
                .unwrap_or(false)
                || parent_key.is_some();

            let uninstall_string = read_string(&key, "UninstallString");
            let quiet_uninstall_string = read_string(&key, "QuietUninstallString");
            let windows_installer = read_u32(&key, "WindowsInstaller").unwrap_or(0) == 1;
            let product_code = if windows_installer {
                guid_from(&name).or_else(|| uninstall_string.as_deref().and_then(guid_from))
            } else {
                uninstall_string.as_deref().and_then(guid_from)
            };
            let display_icon = read_string(&key, "DisplayIcon");
            let installer = detect_installer(
                uninstall_string.as_deref(),
                quiet_uninstall_string.as_deref(),
                windows_installer,
                display_icon.as_deref(),
            );

            // reg.exe always runs against the 64-bit view by default. Mapping
            // 32-bit entries to the literal WOW6432Node path makes export and
            // delete target the same key that was read above.
            let view_path = if view.is_64 {
                view.path.to_string()
            } else {
                view.path
                    .strip_prefix("SOFTWARE\\")
                    .map(|rest| format!("SOFTWARE\\WOW6432Node\\{rest}"))
                    .unwrap_or_else(|| view.path.to_string())
            };
            let registry_path = format!("{}\\{}\\{}", view.hive_label, view_path, name);
            let estimated_kb = read_u32(&key, "EstimatedSize");
            let install_location = read_string(&key, "InstallLocation");
            let is_protected = no_remove
                || system_component
                || parent_key.is_some()
                || install_location
                    .as_deref()
                    .map(|p| safety::is_protected_path(Path::new(p)))
                    .unwrap_or(false);

            let mut tags = Vec::new();
            if system_component {
                tags.push("system-component".to_string());
            }
            if is_update {
                tags.push("update".to_string());
            }
            if quiet_uninstall_string.is_some() {
                tags.push("silent".to_string());
            }
            if install_location.is_none() {
                tags.push("no-location".to_string());
            }

            result.push(AppEntry {
                id: AppEntry::stable_id("reg", &registry_path),
                name: display_name,
                version: read_string(&key, "DisplayVersion"),
                publisher: read_string(&key, "Publisher"),
                install_location,
                install_source: read_string(&key, "InstallSource"),
                uninstall_string,
                quiet_uninstall_string,
                display_icon,
                icon: None,
                source: view.source,
                installer,
                size_bytes: estimated_kb.map(|kb| kb as u64 * 1024),
                install_date: install_date(read_string(&key, "InstallDate")),
                product_code,
                package_full_name: None,
                package_family_name: None,
                registry_path: Some(registry_path),
                is_64_bit: view.is_64,
                is_hidden: system_component || parent_key.is_some() || is_update,
                is_protected,
                is_orphaned: false,
                is_system_component: system_component,
                is_update,
                parent_key_name: parent_key,
                url: read_string(&key, "URLInfoAbout")
                    .or_else(|| read_string(&key, "URLUpdateInfo")),
                startup_count: 0,
                tags,
            });
        }
    }

    // A registry key can be visible through more than one view on some systems.
    let mut seen_ids = std::collections::HashSet::new();
    result.retain(|app| seen_ids.insert(app.id.clone()));
    result.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    result.dedup_by(|a, b| {
        a.name.eq_ignore_ascii_case(&b.name)
            && a.version == b.version
            && a.publisher == b.publisher
            && a.install_location.is_some()
            && a.install_location == b.install_location
    });
    result
}

pub fn orphan_id(name: &str, publisher: &str) -> String {
    AppEntry::stable_id("orphan", &short_hash(&format!("{name}|{publisher}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_install_date() {
        assert_eq!(
            install_date(Some("20240131".into())).as_deref(),
            Some("2024-01-31")
        );
        assert_eq!(
            install_date(Some("2024-01-31".into())).as_deref(),
            Some("2024-01-31")
        );
        assert_eq!(install_date(None), None);
    }

    #[test]
    fn extracts_guid() {
        let text = r#"MsiExec.exe /X{23170F69-40C1-2702-0938-000001000000}"#;
        assert_eq!(
            guid_from(text).as_deref(),
            Some("{23170F69-40C1-2702-0938-000001000000}")
        );
    }

    #[test]
    fn detects_installers() {
        assert_eq!(
            detect_installer(Some("unins000.exe"), None, false, None),
            InstallerKind::Inno
        );
        assert_eq!(
            detect_installer(Some("msiexec /x {X}"), None, false, None),
            InstallerKind::Msi
        );
        // NSIS also ships `uninstall.exe`, which used to be classified as Inno
        // because it contains the `unins` prefix.
        assert_eq!(
            detect_installer(Some("C:\\App\\uninstall.exe"), None, false, None),
            InstallerKind::Nsis
        );
        assert_eq!(
            detect_installer(Some("C:\\App\\unins000.exe"), None, false, None),
            InstallerKind::Inno
        );
    }
}
