use crate::core::models::{AppEntry, AppSource, InstallerKind, PackageEntry};
use crate::core::util::short_hash;
use regex::Regex;
use std::path::{Path, PathBuf};

fn scoop_root() -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    let path = home.join("scoop").join("apps");
    path.exists().then_some(path)
}

fn chocolatey_root() -> Option<PathBuf> {
    let path = PathBuf::from(r"C:\ProgramData\chocolatey\lib");
    path.exists().then_some(path)
}

fn read_json_version(path: &Path) -> Option<(Option<String>, Option<String>)> {
    let text = std::fs::read_to_string(path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let version = value
        .get("version")
        .and_then(|v| v.as_str())
        .map(|v| v.to_string());
    let description = value
        .get("description")
        .and_then(|v| v.as_str())
        .map(|v| v.to_string());
    Some((version, description))
}

fn nuspec_version(text: &str) -> Option<String> {
    let re = Regex::new(r"(?is)<version>\s*([^<]+)\s*</version>").ok()?;
    re.captures(text).map(|cap| cap[1].trim().to_string())
}

fn nuspec_title(text: &str) -> Option<String> {
    let re = Regex::new(r"(?is)<title>\s*([^<]+)\s*</title>").ok()?;
    re.captures(text).map(|cap| cap[1].trim().to_string())
}

pub fn read_scoop_apps() -> Vec<AppEntry> {
    let Some(root) = scoop_root() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for entry in entries.flatten() {
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let current = entry.path().join("current");
        let location = if current.exists() {
            current.clone()
        } else {
            entry.path()
        };
        let manifest = location.join("manifest.json");
        let (version, description) = read_json_version(&manifest).unwrap_or((None, None));

        result.push(AppEntry {
            id: AppEntry::stable_id("scoop", &name),
            name: name.clone(),
            version,
            publisher: Some("Scoop".into()),
            install_location: Some(location.to_string_lossy().to_string()),
            install_source: None,
            uninstall_string: is_safe_pkg_name(&name).then(|| {
                format!("powershell.exe -NoProfile -ExecutionPolicy Bypass -Command \"scoop uninstall {name}\"")
            }),
            quiet_uninstall_string: None,
            display_icon: None,
            icon: None,
            source: AppSource::Scoop,
            installer: InstallerKind::Scoop,
            size_bytes: None,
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
            url: None,
            startup_count: 0,
            tags: vec!["package".into(), "scoop".into()],
        });
        let _ = description;
    }
    result
}

pub fn read_chocolatey_apps() -> Vec<AppEntry> {
    let Some(root) = chocolatey_root() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for entry in entries.flatten() {
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let nuspec = entry
            .path()
            .read_dir()
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .find(|e| {
                e.file_name()
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .ends_with(".nuspec")
            });
        let (version, title) = nuspec
            .and_then(|file| std::fs::read_to_string(file.path()).ok())
            .map(|text| (nuspec_version(&text), nuspec_title(&text)))
            .unwrap_or((None, None));

        result.push(AppEntry {
            id: AppEntry::stable_id("choco", &name),
            name: title.unwrap_or_else(|| name.clone()),
            version,
            publisher: Some("Chocolatey".into()),
            install_location: Some(entry.path().to_string_lossy().to_string()),
            install_source: None,
            uninstall_string: is_safe_pkg_name(&name).then(|| format!("choco uninstall {name} -y")),
            quiet_uninstall_string: None,
            display_icon: None,
            icon: None,
            source: AppSource::Chocolatey,
            installer: InstallerKind::Chocolatey,
            size_bytes: None,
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
            url: None,
            startup_count: 0,
            tags: vec!["package".into(), "chocolatey".into()],
        });
    }
    result
}

pub fn list_packages() -> Vec<PackageEntry> {
    let mut packages = Vec::new();
    if let Some(root) = scoop_root()
        && let Ok(entries) = std::fs::read_dir(root)
    {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let current = entry.path().join("current");
            let manifest = current.join("manifest.json");
            let version = read_json_version(&manifest).and_then(|(v, _)| v);
            packages.push(PackageEntry {
                id: format!("scoop:{name}"),
                name: name.clone(),
                version,
                manager: "scoop".into(),
                install_path: Some(
                    if current.exists() {
                        current
                    } else {
                        entry.path()
                    }
                    .to_string_lossy()
                    .to_string(),
                ),
                uninstall_command: Some(format!("scoop uninstall {name}")),
            });
        }
    }
    if let Some(root) = chocolatey_root()
        && let Ok(entries) = std::fs::read_dir(root)
    {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let nuspec = entry
                .path()
                .read_dir()
                .ok()
                .into_iter()
                .flatten()
                .flatten()
                .find(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .ends_with(".nuspec")
                });
            let version = nuspec
                .and_then(|file| std::fs::read_to_string(file.path()).ok())
                .and_then(|text| nuspec_version(&text));
            packages.push(PackageEntry {
                id: format!("choco:{name}"),
                name: name.clone(),
                version,
                manager: "chocolatey".into(),
                install_path: Some(entry.path().to_string_lossy().to_string()),
                uninstall_command: Some(format!("choco uninstall {name} -y")),
            });
        }
    }
    for app in crate::core::inventory::winget::read_winget_apps() {
        let package_id =
            winget_package_id(app.uninstall_string.as_deref()).unwrap_or_else(|| app.name.clone());
        packages.push(PackageEntry {
            id: format!("winget:{package_id}"),
            name: app.name,
            version: app.version,
            manager: "winget".into(),
            install_path: None,
            uninstall_command: app.uninstall_string,
        });
    }
    packages.sort_by(|a, b| {
        a.manager.cmp(&b.manager).then_with(|| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        })
    });
    packages
}

#[allow(dead_code)]
fn package_id(manager: &str, name: &str) -> String {
    format!("{manager}:{}", short_hash(name))
}

/// Winget needs the exact package id (``Publisher.Package``), not the display
/// name. The inventory stores it inside the generated uninstall command.
fn winget_package_id(uninstall: Option<&str>) -> Option<String> {
    let text = uninstall?;
    let rest = text.get(text.find("--id")? + 4..)?.trim_start();
    let rest = rest.strip_prefix('=').unwrap_or(rest).trim_start();
    if let Some(quoted) = rest.strip_prefix('"') {
        quoted.split('"').next().map(str::to_string)
    } else {
        rest.split_whitespace().next().map(str::to_string)
    }
}

fn is_safe_pkg_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'+'))
}
