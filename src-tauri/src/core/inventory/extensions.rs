use crate::core::models::ExtensionEntry;
use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct Manifest {
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    default_locale: Option<String>,
}

fn localize_name(profile: &Path, manifest: &Manifest) -> String {
    let name = &manifest.name;
    let Some(key) = name
        .strip_prefix("__MSG_")
        .and_then(|v| v.strip_suffix("__"))
    else {
        return name.clone();
    };
    let Some(locale) = manifest.default_locale.as_deref() else {
        return name.clone();
    };
    let path = profile.join("_locales").join(locale).join("messages.json");
    let Ok(text) = std::fs::read_to_string(path) else {
        return name.clone();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return name.clone();
    };
    let key = key.to_ascii_lowercase();
    value
        .as_object()
        .and_then(|map| {
            map.iter()
                .find(|(k, _)| k.to_ascii_lowercase() == key)
                .and_then(|(_, v)| v.get("message"))
                .and_then(|v| v.as_str())
        })
        .map(|v| v.to_string())
        .unwrap_or_else(|| name.clone())
}

fn chromium_browsers() -> Vec<(&'static str, PathBuf)> {
    let Some(local) = crate::core::safety::local_app_data() else {
        return Vec::new();
    };
    vec![
        ("Chrome", local.join(r"Google\Chrome\User Data")),
        ("Edge", local.join(r"Microsoft\Edge\User Data")),
        (
            "Brave",
            local.join(r"BraveSoftware\Brave-Browser\User Data"),
        ),
        ("Vivaldi", local.join(r"Vivaldi\User Data")),
    ]
    .into_iter()
    .filter(|(_, path)| path.exists())
    .collect()
}

fn is_profile(name: &str) -> bool {
    name == "Default" || (name.starts_with("Profile ") && name != "System Profile")
}

fn chromium_enabled(profile: &Path, extension_id: &str) -> bool {
    let prefs = profile.join("Preferences");
    let Ok(text) = std::fs::read_to_string(prefs) else {
        return true;
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return true;
    };
    value
        .get("extensions")
        .and_then(|v| v.get("settings"))
        .and_then(|v| v.get(extension_id))
        .and_then(|v| v.get("state"))
        .and_then(|v| v.as_i64())
        .map(|state| state == 1)
        .unwrap_or(true)
}

fn read_chromium(profile: &Path, browser: &str, profile_name: &str) -> Vec<ExtensionEntry> {
    let root = profile.join("Extensions");
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for entry in entries.flatten() {
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let extension_id = entry.file_name().to_string_lossy().to_string();
        let Ok(versions) = std::fs::read_dir(entry.path()) else {
            continue;
        };
        let mut best: Option<(String, PathBuf, Manifest)> = None;
        for version in versions.flatten() {
            let manifest_path = version.path().join("manifest.json");
            let Ok(text) = std::fs::read_to_string(&manifest_path) else {
                continue;
            };
            let Ok(manifest) = serde_json::from_str::<Manifest>(&text) else {
                continue;
            };
            let version_name = manifest.version.clone().unwrap_or_default();
            let replace = best
                .as_ref()
                .map(|(v, _, _)| compare_versions(&version_name, v).is_gt())
                .unwrap_or(true);
            if replace {
                best = Some((version_name, version.path(), manifest));
            }
        }
        let Some((_, path, manifest)) = best else {
            continue;
        };
        let name = localize_name(profile, &manifest);
        result.push(ExtensionEntry {
            id: format!("ext:chromium:{browser}:{profile_name}:{extension_id}"),
            name,
            version: manifest.version,
            description: manifest.description.filter(|v| !v.is_empty()),
            browser: browser.to_string(),
            profile: profile_name.to_string(),
            path: path.to_string_lossy().to_string(),
            enabled: chromium_enabled(profile, &extension_id),
        });
    }
    result
}

fn read_chromium_all() -> Vec<ExtensionEntry> {
    let mut result = Vec::new();
    for (browser, user_data) in chromium_browsers() {
        let Ok(profiles) = std::fs::read_dir(&user_data) else {
            continue;
        };
        for profile in profiles.flatten() {
            if !profile.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let profile_name = profile.file_name().to_string_lossy().to_string();
            if !is_profile(&profile_name) {
                continue;
            }
            result.extend(read_chromium(&profile.path(), browser, &profile_name));
        }
    }
    result
}

fn read_firefox_all() -> Vec<ExtensionEntry> {
    let Some(app_data) = crate::core::safety::roaming_app_data() else {
        return Vec::new();
    };
    let profiles_root = app_data.join(r"Mozilla\Firefox\Profiles");
    let Ok(profiles) = std::fs::read_dir(profiles_root) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for profile in profiles.flatten() {
        let profile_name = profile.file_name().to_string_lossy().to_string();
        let path = profile.path().join("extensions.json");
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Some(addons) = value.get("addons").and_then(|v| v.as_array()) else {
            continue;
        };
        for addon in addons {
            if addon.get("type").and_then(|v| v.as_str()) != Some("extension") {
                continue;
            }
            let id = addon
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            if id.is_empty() {
                continue;
            }
            let name = addon
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(&id)
                .to_string();
            let addon_path = addon
                .get("path")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            if addon_path.is_empty() {
                continue;
            }
            let enabled = addon
                .get("active")
                .and_then(|v| v.as_bool())
                .unwrap_or(true)
                && !addon
                    .get("userDisabled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
            result.push(ExtensionEntry {
                id: format!("ext:firefox:{profile_name}:{id}"),
                name,
                version: addon
                    .get("version")
                    .and_then(|v| v.as_str())
                    .map(|v| v.to_string()),
                description: addon
                    .get("description")
                    .and_then(|v| v.as_str())
                    .map(|v| v.to_string())
                    .filter(|v| !v.is_empty()),
                browser: "Firefox".into(),
                profile: profile_name.clone(),
                path: addon_path,
                enabled,
            });
        }
    }
    result
}

pub fn list_extensions() -> Vec<ExtensionEntry> {
    let mut result = read_chromium_all();
    result.extend(read_firefox_all());
    result.sort_by(|a, b| {
        a.browser
            .cmp(&b.browser)
            .then_with(|| a.profile.cmp(&b.profile))
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
    });
    result
}

pub fn find_extension(id: &str) -> Option<ExtensionEntry> {
    list_extensions().into_iter().find(|entry| entry.id == id)
}

fn write_json_pretty(path: &Path, value: &Value) -> anyhow::Result<()> {
    let temp = path.with_extension("silgi-tmp");
    std::fs::write(&temp, serde_json::to_vec_pretty(value)?)?;
    std::fs::rename(&temp, path)?;
    Ok(())
}

fn chromium_toggle(entry: &ExtensionEntry, enabled: bool) -> anyhow::Result<()> {
    let extension_dir = Path::new(&entry.path)
        .parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| anyhow::anyhow!("invalid extension path"))?;
    let profile = extension_dir
        .parent()
        .and_then(|p| p.parent())
        .ok_or_else(|| anyhow::anyhow!("could not locate the browser profile"))?;
    let prefs_path = profile.join("Preferences");
    let text = std::fs::read_to_string(&prefs_path)?;
    let mut value: Value = serde_json::from_str(&text)?;
    let extension_id = extension_dir
        .file_name()
        .map(|v| v.to_string_lossy().to_string())
        .unwrap_or_default();
    let state = value
        .get_mut("extensions")
        .and_then(|v| v.get_mut("settings"))
        .and_then(|v| v.get_mut(&extension_id))
        .ok_or_else(|| anyhow::anyhow!("the browser does not track this extension any more"))?;
    let object = state
        .as_object_mut()
        .ok_or_else(|| anyhow::anyhow!("unexpected browser preference format"))?;
    object.insert("state".into(), Value::from(if enabled { 1 } else { 0 }));
    write_json_pretty(&prefs_path, &value)
}

fn firefox_toggle(entry: &ExtensionEntry, enabled: bool) -> anyhow::Result<()> {
    let mut current = Path::new(&entry.path).parent();
    let mut profile = None;
    while let Some(dir) = current {
        if dir.join("extensions.json").exists() {
            profile = Some(dir.to_path_buf());
            break;
        }
        current = dir.parent();
    }
    let profile = profile.ok_or_else(|| anyhow::anyhow!("could not locate the Firefox profile"))?;
    let path = profile.join("extensions.json");
    let text = std::fs::read_to_string(&path)?;
    let mut value: Value = serde_json::from_str(&text)?;
    let addons = value
        .get_mut("addons")
        .and_then(|v| v.as_array_mut())
        .ok_or_else(|| anyhow::anyhow!("unexpected Firefox extension database"))?;
    let addon = addons
        .iter()
        .position(|addon| addon.get("path").and_then(|v| v.as_str()) == Some(entry.path.as_str()))
        .ok_or_else(|| anyhow::anyhow!("the Firefox profile does not track this extension"))?;
    if let Some(object) = addons[addon].as_object_mut() {
        object.insert("userDisabled".into(), Value::from(!enabled));
        object.insert("active".into(), Value::from(enabled));
    }
    write_json_pretty(&path, &value)
}

pub fn set_extension_enabled(id: &str, enabled: bool) -> anyhow::Result<()> {
    let entry = find_extension(id).ok_or_else(|| anyhow::anyhow!("extension not found"))?;
    if !browser_processes(&entry.browser).is_empty() {
        anyhow::bail!("close {} before changing extensions", entry.browser);
    }
    if entry.browser == "Firefox" {
        firefox_toggle(&entry, enabled)
    } else {
        chromium_toggle(&entry, enabled)
    }
}

pub fn remove_extension(id: &str) -> anyhow::Result<()> {
    let entry = find_extension(id).ok_or_else(|| anyhow::anyhow!("extension not found"))?;
    if !browser_processes(&entry.browser).is_empty() {
        anyhow::bail!("close {} before removing extensions", entry.browser);
    }
    if entry.browser == "Firefox" {
        firefox_remove(&entry)
    } else {
        chromium_remove(&entry)
    }
}

fn chromium_remove(entry: &ExtensionEntry) -> anyhow::Result<()> {
    let extension_dir = Path::new(&entry.path)
        .parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| anyhow::anyhow!("invalid extension path"))?;
    let profile = extension_dir
        .parent()
        .and_then(|p| p.parent())
        .ok_or_else(|| anyhow::anyhow!("could not locate the browser profile"))?;
    let prefs_path = profile.join("Preferences");
    if prefs_path.exists()
        && let Ok(text) = std::fs::read_to_string(&prefs_path)
        && let Ok(mut value) = serde_json::from_str::<Value>(&text)
        && let Some(extension_id) = extension_dir.file_name().and_then(|v| v.to_str())
        && let Some(settings) = value
            .get_mut("extensions")
            .and_then(|v| v.get_mut("settings"))
            .and_then(|v| v.as_object_mut())
    {
        settings.remove(extension_id);
        let _ = write_json_pretty(&prefs_path, &value);
    }
    if extension_dir.exists() {
        std::fs::remove_dir_all(&extension_dir)?;
    }
    Ok(())
}

fn firefox_remove(entry: &ExtensionEntry) -> anyhow::Result<()> {
    let mut current = Path::new(&entry.path).parent();
    while let Some(dir) = current {
        let prefs = dir.join("extensions.json");
        if prefs.exists() {
            if let Ok(text) = std::fs::read_to_string(&prefs)
                && let Ok(mut value) = serde_json::from_str::<Value>(&text)
                && let Some(addons) = value.get_mut("addons").and_then(|v| v.as_array_mut())
            {
                addons.retain(|addon| {
                    addon.get("path").and_then(|v| v.as_str()) != Some(entry.path.as_str())
                });
                let _ = write_json_pretty(&prefs, &value);
            }
            break;
        }
        current = dir.parent();
    }
    let target = Path::new(&entry.path);
    if target.is_dir() {
        std::fs::remove_dir_all(target)?;
    } else if target.exists() {
        std::fs::remove_file(target)?;
    }
    Ok(())
}

pub fn browser_processes(browser: &str) -> Vec<String> {
    let names: &[&str] = match browser {
        "Chrome" => &["chrome.exe"],
        "Edge" => &["msedge.exe"],
        "Brave" => &["brave.exe"],
        "Vivaldi" => &["vivaldi.exe"],
        "Firefox" => &["firefox.exe"],
        _ => &[],
    };
    let Ok(output) = crate::core::util::powershell(
        "Get-Process | Select-Object -ExpandProperty ProcessName -Unique",
    ) else {
        return Vec::new();
    };
    let running: Vec<String> = output
        .lines()
        .map(|line| format!("{}.exe", line.trim().to_ascii_lowercase()))
        .collect();
    names
        .iter()
        .filter(|name| running.iter().any(|p| p == *name))
        .map(|name| name.to_string())
        .collect()
}

fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let mut pa = a.split('.');
    let mut pb = b.split('.');
    loop {
        match (pa.next(), pb.next()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (sa, sb) => {
                let sa = sa.unwrap_or("0");
                let sb = sb.unwrap_or("0");
                let ord = match (sa.parse::<u64>(), sb.parse::<u64>()) {
                    (Ok(na), Ok(nb)) => na.cmp(&nb),
                    _ => sa.cmp(sb),
                };
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}
