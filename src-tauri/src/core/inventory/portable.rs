use crate::core::models::{AppEntry, AppSource, InstallerKind};
use crate::core::util::{is_subpath, short_hash};
use std::path::{Path, PathBuf};

fn roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(local) = crate::core::safety::local_app_data() {
        roots.push(local.join("Programs"));
    }
    // Desktop/Downloads/Documents are intentionally not scanned: they contain
    // projects, archives and game folders far more often than real portable
    // applications. Only explicit tool folders and the per-user Programs dir
    // are considered.
    for folder in [
        dirs::home_dir().map(|home| home.join("Tools")),
        dirs::home_dir().map(|home| home.join("Portable")),
        dirs::home_dir().map(|home| home.join("Apps")),
    ]
    .into_iter()
    .flatten()
    {
        roots.push(folder);
    }
    roots
}

fn looks_like_project(dir: &Path) -> bool {
    const MARKERS: [&str; 10] = [
        "package.json",
        "cargo.toml",
        ".git",
        "node_modules",
        "go.mod",
        "requirements.txt",
        "pyproject.toml",
        "pom.xml",
        "build.gradle",
        "composer.json",
    ];
    MARKERS.iter().any(|marker| dir.join(marker).exists())
}

fn is_installer_like(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("setup")
        || name.starts_with("install")
        || name.starts_with("update")
        || name.starts_with("unins")
        || name.contains("crash")
        || name.contains("helper")
}

fn is_uninstaller(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    (name.starts_with("unins") && name.ends_with(".exe"))
        || name == "uninstall.exe"
        || name == "uninstaller.exe"
        || name == "uninst.exe"
}

fn find_exe(dir: &Path, depth: usize) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            let name = path.file_name()?.to_string_lossy().to_string();
            if name.to_ascii_lowercase().ends_with(".exe")
                && !is_uninstaller(&name)
                && !is_installer_like(&name)
            {
                return Some(path);
            }
        } else if path.is_dir() && depth > 1 {
            dirs.push(path);
        }
    }
    for child in dirs {
        if let Some(found) = find_exe(&child, depth - 1) {
            return Some(found);
        }
    }
    None
}

fn contains_uninstaller(dir: &Path, depth: usize) -> bool {
    if depth == 0 {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            if let Some(name) = path.file_name()
                && is_uninstaller(&name.to_string_lossy())
            {
                return true;
            }
        } else if path.is_dir() && depth > 1 {
            dirs.push(path);
        }
    }
    dirs.into_iter()
        .any(|child| contains_uninstaller(&child, depth - 1))
}

fn is_known_location(dir: &Path, known: &[String]) -> bool {
    known.iter().any(|location| {
        let path = Path::new(location);
        !location.trim().is_empty() && (is_subpath(dir, path) || is_subpath(path, dir))
    })
}

fn skip_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "common files",
        "windowsapps",
        "modifiablewindowsapps",
        "microsoft",
        "windows",
        "internet explorer",
        "windows defender",
        "windows media player",
        "windows nt",
        "windows photo viewer",
        "windows portable devices",
        "windows sidebar",
        "uninstall information",
        "reference assemblies",
        "dotnet",
        "msbuild",
    ]
    .contains(&lower.as_str())
}

pub fn read_portable_apps(known_locations: &[String]) -> Vec<AppEntry> {
    let mut result = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for root in roots() {
        if !root.exists() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if skip_name(&name) {
                continue;
            }
            let dir = entry.path();
            let key = dir.to_string_lossy().to_ascii_lowercase();
            if !seen.insert(key) {
                continue;
            }
            if is_known_location(&dir, known_locations) {
                continue;
            }
            if contains_uninstaller(&dir, 3) || looks_like_project(&dir) {
                continue;
            }
            // Require an executable at the top level of the folder. Nested
            // layouts are usually build output or an unpacked archive.
            let Some(exe) = find_exe(&dir, 1) else {
                continue;
            };
            let id = AppEntry::stable_id("portable", &short_hash(&dir.to_string_lossy()));
            result.push(AppEntry {
                id,
                name: name.clone(),
                version: None,
                publisher: None,
                install_location: Some(dir.to_string_lossy().to_string()),
                install_source: None,
                uninstall_string: None,
                quiet_uninstall_string: None,
                display_icon: Some(exe.to_string_lossy().to_string()),
                icon: None,
                source: AppSource::Portable,
                installer: InstallerKind::Unknown,
                size_bytes: Some(crate::core::util::dir_size(&dir)),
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
                tags: vec!["portable".into(), "low-confidence".into()],
            });
        }
    }

    result.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    result
}
