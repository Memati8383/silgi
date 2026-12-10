use crate::core::models::{AppEntry, AppSource, InstallerKind};
use regex::Regex;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use winreg::enums::*;
use winreg::RegKey;

fn unescape_vdf(value: &str) -> String {
    value.replace("\\\\", "\\").replace("\\\"", "\"")
}

fn quoted_pairs(text: &str) -> Vec<(String, String)> {
    let Ok(re) = Regex::new(r#""([^"]+)"\s+"([^"]*)""#) else {
        return Vec::new();
    };
    re.captures_iter(text)
        .map(|cap| (cap[1].to_string(), unescape_vdf(&cap[2])))
        .collect()
}

fn first_value(pairs: &[(String, String)], key: &str) -> Option<String> {
    pairs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.clone())
}

fn steam_install_path() -> Option<PathBuf> {
    if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
        r"Software\Valve\Steam",
        KEY_READ,
    ) {
        if let Ok(path) = key.get_value::<String, _>("SteamPath") {
            let path = PathBuf::from(path);
            if path.exists() {
                return Some(path);
            }
        }
    }
    if let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(
        r"SOFTWARE\WOW6432Node\Valve\Steam",
        KEY_READ | KEY_WOW64_64KEY,
    ) {
        if let Ok(path) = key.get_value::<String, _>("InstallPath") {
            let path = PathBuf::from(path);
            if path.exists() {
                return Some(path);
            }
        }
    }
    let fallback = PathBuf::from(r"C:\Program Files (x86)\Steam");
    fallback.exists().then_some(fallback)
}

fn library_paths(steam: &Path) -> Vec<PathBuf> {
    let mut libraries = HashSet::new();
    libraries.insert(steam.to_path_buf());

    let vdf = steam.join(r"steamapps\libraryfolders.vdf");
    if let Ok(text) = std::fs::read_to_string(&vdf) {
        for (key, value) in quoted_pairs(&text) {
            if key.eq_ignore_ascii_case("path") && value.contains(':') {
                let path = PathBuf::from(value);
                if path.exists() {
                    libraries.insert(path);
                }
            }
        }
    }
    let mut result: Vec<PathBuf> = libraries.into_iter().collect();
    result.sort();
    result
}

pub fn read_steam_apps() -> Vec<AppEntry> {
    let Some(steam) = steam_install_path() else {
        return Vec::new();
    };
    let mut result = Vec::new();

    for library in library_paths(&steam) {
        let steamapps = library.join("steamapps");
        let Ok(entries) = std::fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().to_string();
            if !(file_name.starts_with("appmanifest_") && file_name.ends_with(".acf")) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            let pairs = quoted_pairs(&text);
            let Some(app_id) = first_value(&pairs, "appid") else {
                continue;
            };
            let Some(name) = first_value(&pairs, "name") else {
                continue;
            };
            let install_dir = first_value(&pairs, "installdir").unwrap_or_default();
            let size = first_value(&pairs, "SizeOnDisk")
                .and_then(|v| v.parse::<u64>().ok());
            let location = if install_dir.is_empty() {
                None
            } else {
                Some(
                    steamapps
                        .join("common")
                        .join(install_dir)
                        .to_string_lossy()
                        .to_string(),
                )
            };

            result.push(AppEntry {
                id: AppEntry::stable_id("steam", &app_id),
                name,
                version: None,
                publisher: Some("Steam".into()),
                install_location: location,
                install_source: None,
                uninstall_string: Some(format!("start \"\" \"steam://uninstall/{app_id}\"")),
                quiet_uninstall_string: None,
                display_icon: None,
                icon: None,
                source: AppSource::Steam,
                installer: InstallerKind::Steam,
                size_bytes: size,
                install_date: None,
                product_code: None,
                package_full_name: None,
                package_family_name: None,
                registry_path: None,
                is_64_bit: true,
                is_hidden: false,
                is_protected: false,
                is_orphaned: false,
                is_system_component: false,
                is_update: false,
                parent_key_name: None,
                url: Some(format!("https://store.steampowered.com/app/{app_id}/")),
                startup_count: 0,
                tags: vec!["game".into(), "steam".into(), "appid".into()],
            });
        }
    }

    result.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    result
}
