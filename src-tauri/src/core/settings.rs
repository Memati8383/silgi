use crate::core::models::{HistoryEntry, Settings};
use crate::core::paths;
use anyhow::Result;
use std::fs;

pub fn load() -> Settings {
    fs::read_to_string(paths::settings_path())
        .ok()
        .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
        .unwrap_or_default()
}

pub fn save(settings: &Settings) -> Result<()> {
    fs::create_dir_all(paths::data_dir())?;
    fs::write(
        paths::settings_path(),
        serde_json::to_string_pretty(settings)?,
    )?;
    Ok(())
}

pub fn load_history() -> Vec<HistoryEntry> {
    let mut entries: Vec<HistoryEntry> = fs::read_to_string(paths::history_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    entries.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    entries
}

pub fn save_history(entries: &[HistoryEntry]) -> Result<()> {
    fs::create_dir_all(paths::data_dir())?;
    fs::write(
        paths::history_path(),
        serde_json::to_string_pretty(entries)?,
    )?;
    Ok(())
}

pub fn add_history(entry: HistoryEntry) -> Result<()> {
    let mut entries = load_history();
    entries.retain(|existing| existing.id != entry.id);
    entries.insert(0, entry);
    // Keep the history file bounded; quarantine data stays available separately.
    entries.truncate(500);
    save_history(&entries)
}

pub fn clear_history() -> Result<()> {
    save_history(&[])
}
