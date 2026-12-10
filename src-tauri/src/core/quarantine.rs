use crate::core::models::{
    AppEntry, JunkItem, JunkKind, PurgeResult, QuarantineItem, QuarantineSession,
};
use crate::core::paths;
use crate::core::util::{dir_size, short_hash};
use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

fn move_path(src: &Path, dst: &Path) -> Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    if src.is_dir() {
        copy_dir(src, dst)?;
        fs::remove_dir_all(src)?;
    } else {
        fs::copy(src, dst)?;
        fs::remove_file(src)?;
    }
    Ok(())
}

fn copy_dir(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn item_size(item: &JunkItem) -> u64 {
    match item.kind {
        JunkKind::Dir => dir_size(Path::new(&item.path)),
        JunkKind::File | JunkKind::Shortcut | JunkKind::Prefetch => {
            fs::metadata(&item.path).map(|m| m.len()).unwrap_or(0)
        }
        _ => 0,
    }
}

fn export_registry(key: &str, destination: &Path) -> Result<()> {
    let output = crate::core::util::run_capture(
        "reg.exe",
        &["export", key, &destination.to_string_lossy(), "/y"],
    )?;
    if !destination.exists() {
        anyhow::bail!("registry export failed: {output}");
    }
    Ok(())
}

fn split_reg_value(path: &str) -> Option<(&str, &str)> {
    let index = path.rfind('\\')?;
    let key = &path[..index];
    let value = &path[index + 1..];
    if key.is_empty() || value.is_empty() {
        None
    } else {
        Some((key, value))
    }
}

fn quarantine_one(
    item: &JunkItem,
    index: usize,
    session_dir: &Path,
) -> Result<Option<QuarantineItem>> {
    let files_dir = session_dir.join("files");
    let registry_dir = session_dir.join("registry");
    fs::create_dir_all(&files_dir)?;
    fs::create_dir_all(&registry_dir)?;

    match item.kind {
        JunkKind::Dir | JunkKind::File | JunkKind::Shortcut | JunkKind::Prefetch => {
            let source = PathBuf::from(&item.path);
            if !source.exists() {
                return Ok(None);
            }
            // Never move the app's own files, Windows, or user content, even if
            // an item somehow reached the queue.
            if crate::core::safety::is_protected_path(&source) {
                return Ok(None);
            }
            let file_name = source
                .file_name()
                .map(|v| v.to_string_lossy().to_string())
                .unwrap_or_else(|| format!("item-{index}"));
            let destination = files_dir.join(format!("{index:04}-{file_name}"));
            // Measure before the move: afterwards the source path is gone.
            let size_bytes = item_size(item);
            move_path(&source, &destination)
                .with_context(|| format!("could not move {}", source.display()))?;
            Ok(Some(QuarantineItem {
                kind: item.kind,
                original_path: item.path.clone(),
                stored_path: Some(destination.to_string_lossy().to_string()),
                display_name: item.display_name.clone(),
                size_bytes,
                evidence: item.evidence.clone(),
            }))
        }
        JunkKind::RegKey => {
            if !(item.path.to_ascii_lowercase().starts_with("hkcu\\")
                || item.path.to_ascii_lowercase().starts_with("hklm\\"))
            {
                return Ok(None);
            }
            if crate::core::safety::check_registry_removable(&item.path).is_err() {
                return Ok(None);
            }
            let export = registry_dir.join(format!("{index:04}.reg"));
            export_registry(&item.path, &export)?;
            let output = crate::core::util::run_capture("reg.exe", &["delete", &item.path, "/f"])?;
            let _ = output;
            Ok(Some(QuarantineItem {
                kind: item.kind,
                original_path: item.path.clone(),
                stored_path: Some(export.to_string_lossy().to_string()),
                display_name: item.display_name.clone(),
                size_bytes: 0,
                evidence: item.evidence.clone(),
            }))
        }
        JunkKind::RegValue => {
            let Some((key, value)) = split_reg_value(&item.path) else {
                return Ok(None);
            };
            if crate::core::safety::check_registry_removable(&item.path).is_err() {
                return Ok(None);
            }
            let export = registry_dir.join(format!("{index:04}.reg"));
            export_registry(key, &export)?;
            let _ = crate::core::util::run_capture(
                "reg.exe",
                &["delete", key, "/v", value, "/f"],
            )?;
            Ok(Some(QuarantineItem {
                kind: item.kind,
                original_path: item.path.clone(),
                stored_path: Some(export.to_string_lossy().to_string()),
                display_name: item.display_name.clone(),
                size_bytes: 0,
                evidence: item.evidence.clone(),
            }))
        }
        JunkKind::Service => {
            let config = crate::core::util::run_capture("sc.exe", &["qc", &item.path])?;
            let stored = registry_dir.join(format!("{index:04}-service.txt"));
            let _ = fs::write(&stored, config);
            let _ = crate::core::util::run_capture("sc.exe", &["stop", &item.path]);
            let _ = crate::core::util::run_capture("sc.exe", &["delete", &item.path]);
            Ok(Some(QuarantineItem {
                kind: item.kind,
                original_path: item.path.clone(),
                stored_path: Some(stored.to_string_lossy().to_string()),
                display_name: item.display_name.clone(),
                size_bytes: 0,
                evidence: item.evidence.clone(),
            }))
        }
        JunkKind::Task => {
            let stored = registry_dir.join(format!("{index:04}-task.xml"));
            let xml = crate::core::util::run_capture(
                "schtasks.exe",
                &["/Query", "/TN", &item.path, "/XML"],
            )?;
            let _ = fs::write(&stored, xml);
            let _ = crate::core::util::run_capture(
                "schtasks.exe",
                &["/Delete", "/TN", &item.path, "/F"],
            );
            Ok(Some(QuarantineItem {
                kind: item.kind,
                original_path: item.path.clone(),
                stored_path: Some(stored.to_string_lossy().to_string()),
                display_name: item.display_name.clone(),
                size_bytes: 0,
                evidence: item.evidence.clone(),
            }))
        }
        JunkKind::FirewallRule => Ok(None),
    }
}

pub fn quarantine(app: &AppEntry, items: &[JunkItem]) -> Result<QuarantineSession> {
    if items.is_empty() {
        anyhow::bail!("nothing to remove");
    }
    let id = format!(
        "{}-{}",
        chrono::Local::now().format("%Y%m%d-%H%M%S"),
        short_hash(&format!("{}|{}", app.id, chrono::Local::now().timestamp_nanos_opt().unwrap_or_default()))
    );
    let session_dir = paths::quarantine_dir().join(&id);
    fs::create_dir_all(&session_dir)?;

    let mut stored = Vec::new();
    let mut errors = Vec::new();
    for (index, item) in items.iter().enumerate() {
        match quarantine_one(item, index, &session_dir) {
            Ok(Some(entry)) => stored.push(entry),
            Ok(None) => {}
            Err(error) => errors.push(format!("{}: {error}", item.display_name)),
        }
    }

    let size_bytes = stored.iter().map(|item| item.size_bytes).sum();
    let session = QuarantineSession {
        id: id.clone(),
        app_id: app.id.clone(),
        app_name: app.name.clone(),
        created_at: crate::core::util::now_iso(),
        item_count: stored.len(),
        size_bytes,
        restored: false,
        items: stored,
    };
    let manifest = serde_json::to_string_pretty(&session)?;
    fs::write(session_dir.join("manifest.json"), manifest)?;

    if !errors.is_empty() {
        anyhow::bail!(
            "some items could not be removed: {}",
            errors.join("; ")
        );
    }
    Ok(session)
}

fn clear_readonly(path: &Path) {
    let Ok(metadata) = fs::metadata(path) else {
        return;
    };
    let mut permissions = metadata.permissions();
    if permissions.readonly() {
        permissions.set_readonly(false);
        let _ = fs::set_permissions(path, permissions);
    }
}

fn remove_path_permanently(path: &Path) -> Result<()> {
    if path.is_dir() {
        if fs::remove_dir_all(path).is_err() {
            for entry in walkdir::WalkDir::new(path).into_iter().flatten() {
                clear_readonly(entry.path());
            }
            fs::remove_dir_all(path)?;
        }
    } else {
        if fs::remove_file(path).is_err() {
            clear_readonly(path);
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

fn command_failed(output: &str) -> bool {
    let lower = output.to_ascii_lowercase();
    lower.contains("error:") || lower.contains("error ") || lower.contains("failed")
}

/// Delete leftovers permanently. This is the irreversible counterpart of
/// [`quarantine`]; every item still passes the same protected-location and
/// registry checks, so an unsafe path can never be erased even if it reaches
/// the queue.
fn purge_one(item: &JunkItem) -> Result<u64> {
    match item.kind {
        JunkKind::Dir | JunkKind::File | JunkKind::Shortcut | JunkKind::Prefetch => {
            let path = PathBuf::from(&item.path);
            if !path.exists() {
                Ok(0)
            } else if crate::core::safety::is_protected_path(&path) {
                Err(anyhow::anyhow!("protected location"))
            } else {
                let size = item_size(item);
                remove_path_permanently(&path)
                    .with_context(|| format!("could not delete {}", path.display()))
                    .map(|_| size)
            }
        }
        JunkKind::RegKey => {
            if !(item.path.to_ascii_lowercase().starts_with("hkcu\\")
                || item.path.to_ascii_lowercase().starts_with("hklm\\"))
            {
                Err(anyhow::anyhow!("unsupported registry hive"))
            } else if let Err(error) = crate::core::safety::check_registry_removable(&item.path) {
                Err(anyhow::anyhow!(error))
            } else {
                let output =
                    crate::core::util::run_capture("reg.exe", &["delete", &item.path, "/f"])?;
                if command_failed(&output) {
                    Err(anyhow::anyhow!(output.trim().to_string()))
                } else {
                    Ok(0)
                }
            }
        }
        JunkKind::RegValue => match split_reg_value(&item.path) {
            None => Err(anyhow::anyhow!("invalid registry value path")),
            Some((key, value)) => {
                if let Err(error) = crate::core::safety::check_registry_removable(&item.path) {
                    Err(anyhow::anyhow!(error))
                } else {
                    let output = crate::core::util::run_capture(
                        "reg.exe",
                        &["delete", key, "/v", value, "/f"],
                    )?;
                    if command_failed(&output) {
                        Err(anyhow::anyhow!(output.trim().to_string()))
                    } else {
                        Ok(0)
                    }
                }
            }
        },
        JunkKind::Service => {
            let _ = crate::core::util::run_capture("sc.exe", &["stop", &item.path]);
            let output = crate::core::util::run_capture("sc.exe", &["delete", &item.path])?;
            if command_failed(&output) {
                Err(anyhow::anyhow!(output.trim().to_string()))
            } else {
                Ok(0)
            }
        }
        JunkKind::Task => {
            let output = crate::core::util::run_capture(
                "schtasks.exe",
                &["/Delete", "/TN", &item.path, "/F"],
            )?;
            if command_failed(&output) {
                Err(anyhow::anyhow!(output.trim().to_string()))
            } else {
                Ok(0)
            }
        }
        JunkKind::FirewallRule => Ok(0),
    }
}

pub fn purge(_app: &AppEntry, items: &[JunkItem]) -> PurgeResult {
    let mut result = PurgeResult::default();
    for item in items {
        match purge_one(item) {
            Ok(size) => {
                result.removed += 1;
                result.size_bytes += size;
            }
            Err(error) => result.failed.push(format!("{}: {error}", item.display_name)),
        }
    }
    result
}

pub fn list_sessions() -> Vec<QuarantineSession> {
    let mut sessions = Vec::new();
    let Ok(entries) = fs::read_dir(paths::quarantine_dir()) else {
        return sessions;
    };
    for entry in entries.flatten() {
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let manifest = entry.path().join("manifest.json");
        if let Ok(text) = fs::read_to_string(manifest) {
            if let Ok(session) = serde_json::from_str::<QuarantineSession>(&text) {
                sessions.push(session);
            }
        }
    }
    sessions.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    sessions
}

pub fn restore(session_id: &str) -> Result<Vec<String>> {
    let session_dir = paths::quarantine_dir().join(session_id);
    let manifest_path = session_dir.join("manifest.json");
    let text = fs::read_to_string(&manifest_path).context("quarantine session not found")?;
    let mut session: QuarantineSession = serde_json::from_str(&text)?;
    let mut warnings = Vec::new();

    for item in &session.items {
        match item.kind {
            JunkKind::Dir | JunkKind::File | JunkKind::Shortcut | JunkKind::Prefetch => {
                let Some(stored) = item.stored_path.as_deref() else {
                    continue;
                };
                let source = PathBuf::from(stored);
                let destination = PathBuf::from(&item.original_path);
                if destination.exists() {
                    warnings.push(format!("{} already exists", destination.display()));
                    continue;
                }
                if let Err(error) = move_path(&source, &destination) {
                    warnings.push(format!("{}: {error}", item.original_path));
                }
            }
            JunkKind::RegKey | JunkKind::RegValue => {
                let Some(stored) = item.stored_path.as_deref() else {
                    continue;
                };
                let output = crate::core::util::run_capture("reg.exe", &["import", stored])?;
                if output.to_ascii_lowercase().contains("error") {
                    warnings.push(format!("{}: {output}", item.original_path));
                }
            }
            JunkKind::Service | JunkKind::Task => {
                warnings.push(format!(
                    "{} was removed and cannot be recreated automatically",
                    item.display_name
                ));
            }
            JunkKind::FirewallRule => {}
        }
    }

    session.restored = true;
    let _ = fs::write(manifest_path, serde_json::to_string_pretty(&session)?);
    Ok(warnings)
}

pub fn delete_session(session_id: &str) -> Result<()> {
    let session_dir = paths::quarantine_dir().join(session_id);
    if !session_dir.exists() {
        anyhow::bail!("quarantine session not found");
    }
    fs::remove_dir_all(session_dir)?;
    Ok(())
}
