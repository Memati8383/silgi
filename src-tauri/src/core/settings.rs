use crate::core::models::{HistoryEntry, Settings};
use crate::core::paths;
use crate::core::util::{StateLock, write_json_atomic};
use anyhow::Result;
use std::fs;

pub fn load() -> Settings {
    fs::read_to_string(paths::settings_path())
        .ok()
        .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
        .unwrap_or_default()
}

pub fn save(settings: &Settings) -> Result<()> {
    let path = paths::settings_path();
    let _lock = StateLock::acquire(&path)?;
    write_json_atomic(&path, settings)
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
    let path = paths::history_path();
    let _lock = StateLock::acquire(&path)?;
    write_json_atomic(&path, &entries)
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
