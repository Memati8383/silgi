//! Light/dark/system theme resolution.
//!
//! Slint styles the standard widgets from the system palette, but Silgi's
//! custom layout uses its own token set in `ui/theme.slint`. The backend only
//! has to decide whether the dark palette should be active.

/// Read the Windows "app mode" preference: `AppsUseLightTheme == 0` means dark.
pub fn system_is_dark() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    let path = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    winreg::RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(path)
        .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
        .map(|value| value == 0)
        .unwrap_or(true)
}

/// Resolve the settings value (`system`, `light`, `dark`) to the dark flag.
pub fn resolve(theme: &str) -> bool {
    match theme.trim().to_ascii_lowercase().as_str() {
        "dark" => true,
        "light" => false,
        _ => system_is_dark(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_modes_win_over_the_system() {
        assert!(resolve("dark"));
        assert!(!resolve("light"));
        assert!(resolve("DARK"));
    }

    #[test]
    fn unknown_mode_falls_back_to_the_system() {
        let expected = system_is_dark();
        assert_eq!(resolve("system"), expected);
        assert_eq!(resolve("whatever"), expected);
    }
}
