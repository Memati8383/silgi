use crate::core::paths;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize)]
struct CacheWrite<'a, T> {
    created_at: u64,
    value: &'a T,
}

#[derive(Deserialize)]
struct CacheRead<T> {
    created_at: u64,
    value: T,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn cache_path(name: &str) -> PathBuf {
    paths::data_dir().join(format!("cache-{name}.json"))
}

fn read_value<T: DeserializeOwned>(name: &str, ttl_secs: u64) -> Option<T> {
    let text = fs::read_to_string(cache_path(name)).ok()?;
    let entry = serde_json::from_str::<CacheRead<T>>(&text).ok()?;
    let now = now_secs();
    if now >= entry.created_at && now - entry.created_at <= ttl_secs {
        Some(entry.value)
    } else {
        None
    }
}

fn write_value<T: Serialize>(name: &str, value: &T) {
    if let Ok(text) = serde_json::to_string(&CacheWrite {
        created_at: now_secs(),
        value,
    }) {
        // A partially written cache is harmless: parsing fails and the next
        // call simply rebuilds it.
        let _ = fs::write(cache_path(name), text);
    }
}

/// Return a cached value when it is younger than `ttl_secs`, otherwise rebuild
/// it and refresh the cache. `force` skips the read path, which is what manual
/// refresh actions use.
pub fn cached<T, F>(name: &str, ttl_secs: u64, force: bool, build: F) -> T
where
    T: Serialize + DeserializeOwned,
    F: FnOnce() -> T,
{
    if !force {
        if let Some(value) = read_value(name, ttl_secs) {
            return value;
        }
    }

    let value = build();
    write_value(name, &value);
    value
}

/// Like [`cached`], but only successful results are stored. An error means the
/// caller is told immediately and the next call retries the slow source.
pub fn cached_result<T, E, F>(name: &str, ttl_secs: u64, force: bool, build: F) -> Result<T, E>
where
    T: Serialize + DeserializeOwned,
    F: FnOnce() -> Result<T, E>,
{
    if !force {
        if let Some(value) = read_value(name, ttl_secs) {
            return Ok(value);
        }
    }

    let result = build();
    if let Ok(value) = &result {
        write_value(name, value);
    }
    result
}

pub fn invalidate(name: &str) {
    let _ = fs::remove_file(cache_path(name));
}

/// Remove every cache whose name starts with `prefix`, used when a source can
/// produce several variants (for example the inventory settings combinations).
pub fn invalidate_prefix(prefix: &str) {
    let marker = format!("cache-{prefix}");
    let Ok(entries) = fs::read_dir(paths::data_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(&marker) {
            let _ = fs::remove_file(entry.path());
        }
    }
}
