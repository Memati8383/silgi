use std::path::PathBuf;

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
}

fn portable_mode() -> bool {
    exe_dir()
        .map(|dir| dir.join("portable.flag").exists())
        .unwrap_or(false)
}

pub fn data_dir() -> PathBuf {
    let dir = if portable_mode() {
        exe_dir().unwrap_or_else(|| PathBuf::from(".")).join("data")
    } else {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Silgi")
    };
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn quarantine_dir() -> PathBuf {
    let dir = data_dir().join("quarantine");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn icons_dir() -> PathBuf {
    let dir = data_dir().join("icons");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn logs_dir() -> PathBuf {
    let dir = data_dir().join("logs");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn history_path() -> PathBuf {
    data_dir().join("history.json")
}

pub fn disabled_startup_path() -> PathBuf {
    data_dir().join("disabled-startup.json")
}

pub fn rules_cache_path() -> PathBuf {
    data_dir().join("rules-cache.json")
}
