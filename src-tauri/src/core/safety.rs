use crate::core::models::AppEntry;
use crate::core::util::{is_subpath, normalize_for_compare};
use std::path::{Path, PathBuf};

pub fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

pub fn windows_dir() -> Option<PathBuf> {
    env_path("WINDIR")
}

pub fn program_files() -> Option<PathBuf> {
    env_path("ProgramFiles")
}

pub fn program_files_x86() -> Option<PathBuf> {
    env_path("ProgramFiles(x86)")
}

pub fn program_data() -> Option<PathBuf> {
    env_path("ProgramData")
}

pub fn user_profile() -> Option<PathBuf> {
    env_path("USERPROFILE")
}

pub fn local_app_data() -> Option<PathBuf> {
    env_path("LOCALAPPDATA")
}

pub fn roaming_app_data() -> Option<PathBuf> {
    env_path("APPDATA")
}

fn protected_exact_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for path in [
        windows_dir(),
        program_files(),
        program_files_x86(),
        program_data(),
        user_profile(),
        local_app_data(),
        roaming_app_data(),
        dirs::desktop_dir(),
        dirs::document_dir(),
        dirs::download_dir(),
        dirs::picture_dir(),
        dirs::video_dir(),
        dirs::audio_dir(),
        env_path("PUBLIC"),
    ]
    .into_iter()
    .flatten()
    {
        roots.push(path);
    }
    roots
}

pub fn is_protected_path(path: &Path) -> bool {
    if !path.is_absolute() {
        return true;
    }
    if path
        .components()
        .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return true;
    }

    let normalized = PathBuf::from(normalize_for_compare(path));

    if normalized.parent().is_none() {
        return true;
    }

    // Silgi's own installation and data (settings, quarantine, logs, icons) are
    // never leftovers: erasing them would destroy the app's undo history and
    // could pull the quarantine folder into itself.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let dir = PathBuf::from(normalize_for_compare(dir));
            if is_subpath(&normalized, &dir) {
                return true;
            }
        }
    }
    let own_data = PathBuf::from(normalize_for_compare(&crate::core::paths::data_dir()));
    if is_subpath(&normalized, &own_data) {
        return true;
    }

    if let Some(win) = windows_dir() {
        if is_subpath(&normalized, &win) {
            return true;
        }
    }

    for root in protected_exact_roots() {
        let root = PathBuf::from(normalize_for_compare(&root));
        if normalized == root {
            return true;
        }
    }

    // User content folders are protected together with everything inside them.
    for folder in [
        dirs::desktop_dir(),
        dirs::document_dir(),
        dirs::download_dir(),
        dirs::picture_dir(),
        dirs::video_dir(),
        dirs::audio_dir(),
    ]
    .into_iter()
    .flatten()
    {
        if is_subpath(&normalized, &folder) {
            return true;
        }
    }

    if let Some(pf) = program_files() {
        if is_subpath(&normalized, &pf.join("Common Files"))
            || is_subpath(&normalized, &pf.join("WindowsApps"))
        {
            return true;
        }
    }
    if let Some(pf86) = program_files_x86() {
        if is_subpath(&normalized, &pf86.join("Common Files"))
            || is_subpath(&normalized, &pf86.join("WindowsApps"))
        {
            return true;
        }
    }
    if let Some(pd) = program_data() {
        if is_subpath(&normalized, &pd.join("Microsoft"))
            || is_subpath(&normalized, &pd.join("Package Cache"))
        {
            return true;
        }
    }
    if let Some(users) = user_profile().and_then(|p| p.parent().map(|p| p.to_path_buf())) {
        if normalized == PathBuf::from(normalize_for_compare(&users))
            || normalized == PathBuf::from(normalize_for_compare(&users.join("Public")))
        {
            return true;
        }
    }

    false
}

pub fn is_other_app_path(path: &Path, apps: &[AppEntry], current_id: &str) -> bool {
    let target = normalize_for_compare(path);
    for app in apps {
        if app.id == current_id {
            continue;
        }
        let Some(location) = app.install_location.as_deref() else {
            continue;
        };
        if location.trim().is_empty() {
            continue;
        }
        let other = normalize_for_compare(Path::new(location));
        if other.is_empty() {
            continue;
        }
        if target == other {
            return true;
        }
        // The target is a shared parent of another installed program.
        if other.starts_with(&(target.clone() + "\\")) {
            return true;
        }
        // The target lives inside another installed program.
        if target.starts_with(&(other + "\\")) {
            return true;
        }
    }
    false
}

pub fn check_removable(path: &Path, apps: &[AppEntry], current_id: &str) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("empty path".into());
    }
    if is_protected_path(path) {
        return Err("protected Windows or user location".into());
    }
    if is_other_app_path(path, apps, current_id) {
        return Err("belongs to another installed program".into());
    }
    Ok(())
}

pub fn check_registry_removable(key: &str) -> Result<(), String> {
    let lower = key.to_ascii_lowercase();
    if !(lower.starts_with("hklm\\") || lower.starts_with("hkcu\\")) {
        return Err("only HKLM and HKCU keys can be removed".into());
    }
    // Individual startup values are safe to remove even though they live under
    // a protected Microsoft key; the key itself is never deleted.
    if lower.contains("\\currentversion\\run\\")
        || lower.contains("\\currentversion\\runonce\\")
    {
        return Ok(());
    }
    let protected = [
        "hklm\\system",
        "hklm\\security",
        "hklm\\sam",
        "hklm\\software\\classes",
        "hklm\\software\\microsoft",
        "hklm\\software\\wow6432node\\microsoft",
        "hkcu\\software\\microsoft",
        "hkcu\\software\\classes",
        "hkcu\\environment",
        "hkcu\\keyboard layout",
    ];
    for prefix in protected {
        if lower == prefix || lower.starts_with(&(prefix.to_string() + "\\")) {
            return Err("protected registry location".into());
        }
    }
    Ok(())
}

pub fn is_elevated() -> bool {
    #[cfg(windows)]
    unsafe {
        windows::Win32::UI::Shell::IsUserAnAdmin().as_bool()
    }
    #[cfg(not(windows))]
    {
        false
    }
}
