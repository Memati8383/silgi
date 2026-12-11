use crate::core::models::AppEntry;
use crate::core::util::{is_subpath, normalize_for_compare};
use std::path::{Path, PathBuf};

pub fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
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
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let dir = PathBuf::from(normalize_for_compare(dir));
        if is_subpath(&normalized, &dir) {
            return true;
        }
    }
    let own_data = PathBuf::from(normalize_for_compare(&crate::core::paths::data_dir()));
    if is_subpath(&normalized, &own_data) {
        return true;
    }

    if let Some(win) = windows_dir()
        && is_subpath(&normalized, &win)
    {
        return true;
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

    if let Some(pf) = program_files()
        && (is_subpath(&normalized, &pf.join("Common Files"))
            || is_subpath(&normalized, &pf.join("WindowsApps")))
    {
        return true;
    }
    if let Some(pf86) = program_files_x86()
        && (is_subpath(&normalized, &pf86.join("Common Files"))
            || is_subpath(&normalized, &pf86.join("WindowsApps")))
    {
        return true;
    }
    if let Some(pd) = program_data()
        && (is_subpath(&normalized, &pd.join("Microsoft"))
            || is_subpath(&normalized, &pd.join("Package Cache")))
    {
        return true;
    }
    if let Some(users) = user_profile().and_then(|p| p.parent().map(|p| p.to_path_buf())) {
        if normalized == normalize_for_compare(&users) {
            return true;
        }
        // The shared `Public` tree belongs to every account on the machine:
        // an elevated purge must never delete files other users can see.
        if is_subpath(&normalized, &users.join("Public")) {
            return true;
        }
        // Any other user's profile is off limits too — only the current
        // profile's vendor folders stay removable.
        if let Some(profile) = user_profile()
            && is_subpath(&normalized, &users)
            && !is_subpath(&normalized, &profile)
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
    // a protected Microsoft key; the key itself is never deleted. Only a leaf
    // value qualifies — without the leaf check a path like
    // `...\CurrentVersion\Run\SubKey` would delete the whole subtree below it,
    // and the deny-list must not be reachable through that exception.
    let run_leaf = |lower: &str, marker: &str| -> bool {
        lower
            .split(marker)
            .nth(1)
            .is_some_and(|rest| !rest.is_empty() && !rest.contains('\\'))
    };
    if run_leaf(&lower, "\\currentversion\\run\\")
        || run_leaf(&lower, "\\currentversion\\runonce\\")
    {
        return Ok(());
    }
    // An Uninstall entry is the record of a single installed program — exactly
    // what an uninstaller is supposed to remove. Only a leaf entry qualifies:
    // the `Uninstall` key itself and everything above it stays protected, and
    // the deny-list below still applies to every other Microsoft key.
    if let Some(rest) = lower.split("\\currentversion\\uninstall\\").nth(1)
        && !rest.is_empty()
        && !rest.contains('\\')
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::AppEntry;

    fn app_with_location(id: &str, location: &str) -> AppEntry {
        AppEntry {
            id: id.to_string(),
            name: id.to_string(),
            install_location: Some(location.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn relative_paths_are_protected() {
        assert!(is_protected_path(Path::new("relative\\path")));
        assert!(is_protected_path(Path::new("")));
    }

    #[test]
    fn parent_traversal_is_protected() {
        assert!(is_protected_path(Path::new("C:\\Windows\\..\\SomeFolder")));
    }

    #[test]
    fn windows_tree_is_protected() {
        if let Some(win) = windows_dir() {
            assert!(is_protected_path(&win));
            assert!(is_protected_path(&win.join("System32")));
            assert!(is_protected_path(&win.join("Prefetch")));
        }
    }

    #[test]
    fn profile_roots_are_protected() {
        if let Some(profile) = user_profile() {
            assert!(is_protected_path(&profile));
            if let Some(desktop) = dirs::desktop_dir() {
                assert!(is_protected_path(&desktop));
                assert!(is_protected_path(&desktop.join("shortcut.lnk")));
            }
        }
        if let Some(documents) = dirs::document_dir() {
            assert!(is_protected_path(&documents.join("report.docx")));
        }
    }

    #[test]
    fn program_files_roots_are_protected() {
        if let Some(pf) = program_files() {
            assert!(is_protected_path(&pf));
            assert!(is_protected_path(&pf.join("Common Files\\shared.dll")));
            assert!(is_protected_path(&pf.join("WindowsApps\\package")));
        }
        if let Some(pd) = program_data() {
            assert!(is_protected_path(&pd.join("Microsoft\\Edge")));
            assert!(is_protected_path(&pd.join("Package Cache\\cache")));
        }
    }

    #[test]
    fn vendor_folders_are_removable() {
        let local = local_app_data().expect("LOCALAPPDATA must be set on Windows");
        assert!(!is_protected_path(&local.join("SomeVendor\\SomeApp")));
        if let Some(roaming) = roaming_app_data() {
            assert!(!is_protected_path(&roaming.join("SomeVendor\\data")));
        }
    }

    #[test]
    fn check_removable_rejects_empty_and_protected() {
        assert!(check_removable(Path::new(""), &[], "me").is_err());
        if let Some(win) = windows_dir() {
            assert!(check_removable(&win.join("System32"), &[], "me").is_err());
        }
    }

    #[test]
    fn other_app_paths_are_recognized() {
        let apps = vec![app_with_location("other", r"C:\Program Files\Other")];
        // Lives inside another program.
        assert!(is_other_app_path(
            Path::new(r"C:\Program Files\Other\bin"),
            &apps,
            "me"
        ));
        // Shared parent of another program.
        assert!(is_other_app_path(
            Path::new(r"C:\Program Files"),
            &apps,
            "me"
        ));
        // The other app's own folder, when it is the app being uninstalled.
        assert!(!is_other_app_path(
            Path::new(r"C:\Program Files\Other"),
            &apps,
            "other"
        ));
        // Unrelated folder with a similar name.
        assert!(!is_other_app_path(
            Path::new(r"C:\Tools\Other"),
            &apps,
            "me"
        ));
    }

    #[test]
    fn registry_keys_follow_allow_and_deny_rules() {
        // Only HKLM and HKCU are ever removable.
        assert!(check_registry_removable("HKCR\\Software\\Vendor").is_err());
        assert!(check_registry_removable("HKEY_USERS\\S-1-5\\Software").is_err());
        // System hives are denied.
        assert!(check_registry_removable("HKLM\\SYSTEM\\CurrentControlSet").is_err());
        assert!(check_registry_removable("HKLM\\SOFTWARE\\Microsoft\\Windows").is_err());
        assert!(check_registry_removable("HKCU\\Software\\Microsoft\\Edge").is_err());
        // Vendor keys are allowed.
        assert!(check_registry_removable("HKLM\\SOFTWARE\\SomeVendor\\App").is_ok());
        assert!(check_registry_removable("HKCU\\Software\\SomeVendor\\App").is_ok());
        // Individual Run values are allowed even under the Microsoft key.
        assert!(
            check_registry_removable(
                "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\\MyApp"
            )
            .is_ok()
        );
        assert!(
            check_registry_removable(
                "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\RunOnce\\MyApp"
            )
            .is_ok()
        );
        // ...but the Run key itself is not.
        assert!(
            check_registry_removable("HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run")
                .is_err()
        );
        // A subkey under Run is a subtree, not a value: deleting it would take
        // every startup entry below it with it.
        assert!(
            check_registry_removable(
                "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\\SubKey\\Deeper"
            )
            .is_err()
        );
        assert!(
            check_registry_removable(
                "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\RunOnce\\Nested\\Deeper"
            )
            .is_err()
        );
    }

    #[test]
    fn other_users_and_public_are_protected() {
        if let Some(users) = user_profile().and_then(|p| p.parent().map(|p| p.to_path_buf())) {
            if let Some(profile) = user_profile().map(|p| p.to_string_lossy().to_string()) {
                let other = users.join("SomeOtherUser");
                if !normalize_for_compare(&other)
                    .starts_with(&normalize_for_compare(std::path::Path::new(&profile)))
                {
                    assert!(is_protected_path(&other.join("Documents\\file.txt")));
                }
            }
            assert!(is_protected_path(
                &users.join("Public\\Desktop\\shared.lnk")
            ));
            assert!(is_protected_path(&users.join("Public")));
        }
    }

    #[test]
    fn uninstall_entries_are_removable_but_their_parents_are_not() {
        // The record of a single installed program: removable, otherwise a
        // force-clean could never take the app off the list.
        assert!(
            check_registry_removable(
                "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{1234-ABCD}"
            )
            .is_ok()
        );
        assert!(
            check_registry_removable(
                "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\My App"
            )
            .is_ok()
        );
        assert!(
            check_registry_removable(
                "HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\7-Zip"
            )
            .is_ok()
        );
        // The Uninstall container and the Microsoft tree above it stay
        // protected: only a leaf entry may be deleted.
        assert!(
            check_registry_removable(
                "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall"
            )
            .is_err()
        );
        assert!(
            check_registry_removable(
                "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Nested\\Deeper"
            )
            .is_err()
        );
        // Microsoft keys that are not Uninstall entries remain denied.
        assert!(check_registry_removable("HKLM\\SOFTWARE\\Microsoft\\Edge").is_err());
        assert!(
            check_registry_removable("HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion").is_err()
        );
    }
}
