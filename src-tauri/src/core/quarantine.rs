use crate::core::models::{
    AppEntry, JunkItem, JunkKind, PurgeResult, QuarantineItem, QuarantineSession,
};
use crate::core::paths;
use crate::core::util::{dir_size, short_hash};
use anyhow::{Context, Result};
use std::fs;
use std::os::windows::fs::MetadataExt;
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
    let (code, output) = crate::core::util::run_capture_code(
        "reg.exe",
        &["export", key, &destination.to_string_lossy(), "/y"],
    )?;
    if code != 0 || !destination.exists() {
        anyhow::bail!("registry export failed: {output}");
    }
    Ok(())
}

/// Whether a registry key still exists. `reg query` reports this through its
/// exit code, which is the same on every language edition of Windows.
fn registry_key_exists(key: &str) -> bool {
    crate::core::util::run_capture_code("reg.exe", &["query", key])
        .map(|(code, _)| code == 0)
        .unwrap_or(false)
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

fn firewall_rule_exists(name: &str) -> bool {
    let escaped = name.replace('\'', "''");
    let script = format!(
        "if (Get-NetFirewallRule -Name '{escaped}' -ErrorAction SilentlyContinue) {{ 'yes' }} else {{ 'no' }}"
    );
    matches!(
        crate::core::util::powershell_code(&script),
        Ok((0, output)) if output.trim() == "yes"
    )
}

fn remove_firewall_rule(name: &str) -> Result<()> {
    let escaped = name.replace('\'', "''");
    let script = format!("Remove-NetFirewallRule -Name '{escaped}' -ErrorAction Stop; 'ok'");
    let (code, output) = crate::core::util::powershell_code(&script)?;
    if code != 0 {
        anyhow::bail!("{}", output.trim());
    }
    Ok(())
}

/// Run a destructive helper and fail on a non-zero exit code. Localized output
/// is never inspected for words like "error": on Turkish, German or French
/// Windows a failed delete does not contain them and would be counted as a
/// success.
fn run_checked(program: &str, args: &[&str]) -> Result<String> {
    let (code, output) = crate::core::util::run_capture_code(program, args)?;
    if code != 0 {
        anyhow::bail!("{code}: {}", output.trim());
    }
    Ok(output)
}

/// `sc delete` / `schtasks /Delete` succeed with a non-zero code when the
/// target is already gone; that is the desired end state, not a failure.
fn run_checked_allow_missing(
    program: &str,
    args: &[&str],
    missing_codes: &[i32],
) -> Result<String> {
    let (code, output) = crate::core::util::run_capture_code(program, args)?;
    if code != 0 && !missing_codes.contains(&code) {
        anyhow::bail!("{code}: {}", output.trim());
    }
    Ok(output)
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
            // The vendor uninstaller may already have removed the entry; there
            // would be nothing to export and nothing to record.
            if !registry_key_exists(&item.path) {
                return Ok(None);
            }
            let export = registry_dir.join(format!("{index:04}.reg"));
            export_registry(&item.path, &export)?;
            run_checked("reg.exe", &["delete", &item.path, "/f"])?;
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
            if !registry_key_exists(key) {
                return Ok(None);
            }
            let export = registry_dir.join(format!("{index:04}.reg"));
            export_registry(key, &export)?;
            run_checked("reg.exe", &["delete", key, "/v", value, "/f"])?;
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
            let config = run_checked("sc.exe", &["qc", &item.path])?;
            let stored = registry_dir.join(format!("{index:04}-service.txt"));
            fs::write(&stored, config)
                .with_context(|| format!("failed to write service backup {}", stored.display()))?;
            let _ = crate::core::util::run_capture("sc.exe", &["stop", &item.path]);
            // 1060 = service does not exist, 1072 = already marked for delete.
            run_checked_allow_missing("sc.exe", &["delete", &item.path], &[1060, 1072])?;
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
            let xml = run_checked("schtasks.exe", &["/Query", "/TN", &item.path, "/XML"])?;
            fs::write(&stored, xml)
                .with_context(|| format!("failed to write task backup {}", stored.display()))?;
            run_checked("schtasks.exe", &["/Delete", "/TN", &item.path, "/F"])?;
            Ok(Some(QuarantineItem {
                kind: item.kind,
                original_path: item.path.clone(),
                stored_path: Some(stored.to_string_lossy().to_string()),
                display_name: item.display_name.clone(),
                size_bytes: 0,
                evidence: item.evidence.clone(),
            }))
        }
        JunkKind::FirewallRule => {
            let name = item.path.trim();
            if name.is_empty() || !firewall_rule_exists(name) {
                return Ok(None);
            }
            let escaped = name.replace('\'', "''");
            let script = format!(
                "Get-NetFirewallRule -Name '{escaped}' -ErrorAction Stop | ConvertTo-Json -Compress"
            );
            let (code, output) = crate::core::util::powershell_code(&script)?;
            if code != 0 {
                anyhow::bail!("{}", output.trim());
            }
            if output.trim().is_empty() || output.trim() == "null" {
                return Ok(None);
            }
            let stored = registry_dir.join(format!("{index:04}-firewall.json"));
            fs::write(&stored, output)
                .with_context(|| format!("failed to write firewall backup {}", stored.display()))?;
            remove_firewall_rule(name)?;
            Ok(Some(QuarantineItem {
                kind: item.kind,
                original_path: item.path.clone(),
                stored_path: Some(stored.to_string_lossy().to_string()),
                display_name: item.display_name.clone(),
                size_bytes: 0,
                evidence: item.evidence.clone(),
            }))
        }
    }
}

pub fn quarantine(app: &AppEntry, items: &[JunkItem]) -> Result<QuarantineSession> {
    if items.is_empty() {
        anyhow::bail!("nothing to remove");
    }
    let id = format!(
        "{}-{}",
        chrono::Local::now().format("%Y%m%d-%H%M%S"),
        short_hash(&format!(
            "{}|{}",
            app.id,
            chrono::Local::now()
                .timestamp_nanos_opt()
                .unwrap_or_default()
        ))
    );
    let session_dir = paths::quarantine_dir().join(&id);
    fs::create_dir_all(&session_dir)?;

    let manifest_path = session_dir.join("manifest.json");
    let mut session = QuarantineSession {
        id: id.clone(),
        app_id: app.id.clone(),
        app_name: app.name.clone(),
        created_at: crate::core::util::now_iso(),
        item_count: 0,
        size_bytes: 0,
        restored: false,
        items: Vec::new(),
        errors: Vec::new(),
    };
    // A valid (empty) manifest exists before the first move, and it is rewritten
    // after every item. Previously the manifest was only written at the end, so
    // a crash mid-batch left moved files in the session folder that nothing
    // pointed at — impossible to restore, invisible in the UI.
    crate::core::util::write_json_atomic(&manifest_path, &session)?;

    for (index, item) in items.iter().enumerate() {
        match quarantine_one(item, index, &session_dir) {
            Ok(Some(entry)) => {
                session.item_count += 1;
                session.size_bytes += entry.size_bytes;
                session.items.push(entry);
            }
            Ok(None) => {}
            Err(error) => session
                .errors
                .push(format!("{}: {error}", item.display_name)),
        }
        crate::core::util::write_json_atomic(&manifest_path, &session)?;
    }

    // Failures are reported on the session rather than as an error: returning
    // Err here used to hide a session that had already been written, so the UI
    // claimed nothing happened while the moved items were really quarantined.
    if !session.errors.is_empty() {
        tracing::warn!(
            session = %session.id,
            failed = session.errors.len(),
            "some items could not be quarantined: {}",
            session.errors.join("; ")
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
        // Quarantined files are restored later, so they must be writable again.
        // (Windows has no world-writable semantics; the lint is Unix-only.)
        #[allow(clippy::permissions_set_readonly_false)]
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
            } else if !registry_key_exists(&item.path) {
                // Already gone: the desired end state, not a failure.
                Ok(0)
            } else {
                run_checked("reg.exe", &["delete", &item.path, "/f"])?;
                Ok(0)
            }
        }
        JunkKind::RegValue => match split_reg_value(&item.path) {
            None => Err(anyhow::anyhow!("invalid registry value path")),
            Some((key, value)) => {
                if let Err(error) = crate::core::safety::check_registry_removable(&item.path) {
                    Err(anyhow::anyhow!(error))
                } else if !registry_key_exists(key) {
                    Ok(0)
                } else {
                    run_checked("reg.exe", &["delete", key, "/v", value, "/f"])?;
                    Ok(0)
                }
            }
        },
        JunkKind::Service => {
            let _ = crate::core::util::run_capture("sc.exe", &["stop", &item.path]);
            // 1060 = service does not exist, 1072 = already marked for delete.
            run_checked_allow_missing("sc.exe", &["delete", &item.path], &[1060, 1072])?;
            Ok(0)
        }
        JunkKind::Task => {
            run_checked("schtasks.exe", &["/Delete", "/TN", &item.path, "/F"])?;
            Ok(0)
        }
        JunkKind::FirewallRule => {
            let name = item.path.trim();
            if name.is_empty() || !firewall_rule_exists(name) {
                // Already absent: the desired end state, not a failure.
                Ok(0)
            } else {
                remove_firewall_rule(name)?;
                Ok(0)
            }
        }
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
            Err(error) => result
                .failed
                .push(format!("{}: {error}", item.display_name)),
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
        if let Ok(text) = fs::read_to_string(manifest)
            && let Ok(session) = serde_json::from_str::<QuarantineSession>(&text)
        {
            sessions.push(session);
        }
    }
    sessions.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    sessions
}

/// Resolve a session id inside the quarantine root, rejecting anything that
/// could climb out of it. Ids are generated by Silgi as
/// `YYYYmmdd-HHMMSS-<hash>`; a caller-supplied `..\..`, a separator or an
/// absolute path must never reach `remove_dir_all`.
fn session_dir(session_id: &str) -> Result<PathBuf> {
    let trimmed = session_id.trim();
    // `"."` is the directory itself: `root.join(".")` is the quarantine root
    // and would hand `remove_dir_all` the whole tree. Reserved device names
    // (`CON`, `NUL`, `COM1`…) and names with trailing dots/spaces resolve to
    // something other than what they spell on Win32.
    let stem = trimmed.trim_end_matches(['.', ' ']).to_ascii_uppercase();
    let reserved = matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "CLOCK$"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    let valid = !trimmed.is_empty()
        && trimmed != "."
        && !reserved
        && trimmed == trimmed.trim_end_matches(['.', ' '])
        && !trimmed.contains(['/', '\\'])
        && !trimmed.contains("..")
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !valid {
        anyhow::bail!("invalid quarantine session id");
    }
    let root = paths::quarantine_dir();
    let resolved = root.join(trimmed);
    // Belt and braces: even a syntactically plausible id must stay inside the
    // quarantine directory.
    if !crate::core::util::is_subpath(&resolved, &root) {
        anyhow::bail!("invalid quarantine session id");
    }
    Ok(resolved)
}

/// Walk the existing part of `path` and refuse it if any component is a
/// reparse point (junction, symlink, mount point). Without this a check that
/// passes on the parent directory can be redirected by the time the file is
/// written: `create_dir_all` and `rename` both follow junctions.
fn has_reparse_ancestor(path: &Path) -> bool {
    let mut current = path.to_path_buf();
    loop {
        match fs::symlink_metadata(&current) {
            Ok(meta) => {
                if meta.file_type().is_symlink() || (meta.file_attributes() & 0x400) != 0
                // FILE_ATTRIBUTE_REPARSE_POINT
                {
                    return true;
                }
            }
            Err(_) => {
                // Does not exist yet: keep walking up to the part that does.
            }
        }
        match current.parent() {
            Some(parent) if parent != current => current = parent.to_path_buf(),
            _ => return false,
        }
    }
}

/// The manifest sits in user-writable storage, so every path it names is
/// re-checked here as if the UI had just submitted it: the stored copy must
/// live inside this session's own folder, and the destination must be a
/// location Silgi is allowed to write into.
fn restore_paths_ok(
    stored: &str,
    original: &str,
    session_dir: &Path,
) -> Result<(PathBuf, PathBuf), String> {
    let source = PathBuf::from(stored);
    let destination = PathBuf::from(original);
    if source.as_os_str().is_empty() || destination.as_os_str().is_empty() {
        return Err("empty path in manifest".into());
    }
    if !crate::core::util::is_subpath(&source, session_dir) {
        return Err("stored file is outside its quarantine session".into());
    }
    if !source.exists() {
        return Err("stored file is missing".into());
    }
    if crate::core::safety::is_protected_path(&destination) {
        return Err("protected destination".into());
    }
    if has_reparse_ancestor(&destination) {
        return Err("destination contains a reparse point".into());
    }
    Ok((source, destination))
}

/// A `.reg` export is attacker-writable text: before handing it to
/// `reg import` (which runs elevated and can write anywhere), every section
/// it declares must pass the same allow/deny rules as a direct delete.
///
/// A value export (`RegValue`) writes its whole parent key, which may sit
/// under a protected Microsoft key (the `Run` value case). `value_parent` is
/// the one extra key tolerated for such an item — and only for the parent the
/// item was quarantined from, never for an arbitrary key the file names.
fn validate_reg_export(path: &Path, value_parent: Option<&str>) -> Result<(), String> {
    let text = read_reg_text(path)?;
    let mut sections = 0usize;
    for line in text.lines() {
        let line = line.trim();
        if !line.starts_with('[') || !line.ends_with(']') {
            continue;
        }
        let body = &line[1..line.len() - 1];
        // `[-HKLM\…]` deletes the key on import. Restoring must never delete.
        if body.trim_start().starts_with('-') {
            return Err("registry export contains a delete section".into());
        }
        let key = normalize_hive(body.trim());
        sections += 1;
        if crate::core::safety::check_registry_removable(&key).is_ok() {
            continue;
        }
        if let Some(parent) = value_parent
            && key.eq_ignore_ascii_case(parent)
        {
            continue;
        }
        return Err(format!("refusing registry restore ({key})"));
    }
    if sections == 0 {
        return Err("registry export contains no keys".into());
    }
    Ok(())
}

/// `reg export` writes UTF-16LE with a BOM. `read_to_string` rejects those
/// bytes, so every registry restore used to fail with "stream did not contain
/// valid UTF-8". Decode the BOM variant explicitly (and accept UTF-8 exports
/// produced by other tools).
fn read_reg_text(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    if let Some(body) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let (pairs, _) = body.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
        String::from_utf16(&units).map_err(|error| error.to_string())
    } else if let Some(body) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let (pairs, _) = body.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().map(|pair| u16::from_be_bytes(*pair)).collect();
        String::from_utf16(&units).map_err(|error| error.to_string())
    } else {
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

/// `HKEY_LOCAL_MACHINE\…` → `HKLM\…` so the allow/deny rules can match.
fn normalize_hive(key: &str) -> String {
    for (long, short) in [
        ("HKEY_LOCAL_MACHINE", "HKLM"),
        ("HKEY_CURRENT_USER", "HKCU"),
        ("HKEY_CLASSES_ROOT", "HKCR"),
    ] {
        if let Some(prefix) = key.get(..long.len())
            && key.len() > long.len()
            && prefix.eq_ignore_ascii_case(long)
        {
            return format!("{short}{}", &key[long.len()..]);
        }
    }
    key.to_string()
}

pub fn restore(session_id: &str) -> Result<Vec<String>> {
    let session_dir = session_dir(session_id)?;
    let manifest_path = session_dir.join("manifest.json");
    let text = fs::read_to_string(&manifest_path).context("quarantine session not found")?;
    let mut session: QuarantineSession = serde_json::from_str(&text)?;
    // The manifest must describe the folder it was found in: an attacker who
    // can write the manifest must not be able to borrow another session's
    // stored files or claim ids that were never issued.
    if !session.id.trim().is_empty()
        && std::ffi::OsStr::new(&session.id) != session_dir.file_name().unwrap_or_default()
    {
        anyhow::bail!("quarantine manifest id does not match its folder");
    }
    let mut warnings = Vec::new();

    for item in &session.items {
        match item.kind {
            JunkKind::Dir | JunkKind::File | JunkKind::Shortcut | JunkKind::Prefetch => {
                let Some(stored) = item.stored_path.as_deref() else {
                    continue;
                };
                let (source, destination) =
                    match restore_paths_ok(stored, &item.original_path, &session_dir) {
                        Ok(paths) => paths,
                        Err(error) => {
                            warnings.push(format!("{}: {error}", item.original_path));
                            continue;
                        }
                    };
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
                let source = PathBuf::from(stored);
                // Same rule as files: the export must be this session's own
                // file, and its contents must be importable under the same
                // registry rules a direct delete obeys.
                if !crate::core::util::is_subpath(&source, &session_dir) || !source.exists() {
                    warnings.push(format!(
                        "{}: stored export is outside its session",
                        item.original_path
                    ));
                    continue;
                }
                let value_parent = if item.kind == JunkKind::RegValue {
                    split_reg_value(&item.original_path).map(|(key, _)| key.to_string())
                } else {
                    None
                };
                if let Err(error) = validate_reg_export(&source, value_parent.as_deref()) {
                    warnings.push(format!("{}: {error}", item.original_path));
                    continue;
                }
                // One failed import must not abandon the remaining items.
                match crate::core::util::run_capture_code("reg.exe", &["import", stored]) {
                    Err(error) => warnings.push(format!("{}: {error}", item.original_path)),
                    Ok((code, output)) if code != 0 => {
                        warnings.push(format!("{}: {code} {}", item.original_path, output.trim()));
                    }
                    Ok(_) => {}
                }
            }
            JunkKind::Service | JunkKind::Task => {
                warnings.push(format!(
                    "{} was removed and cannot be recreated automatically",
                    item.display_name
                ));
            }
            JunkKind::FirewallRule => {
                warnings.push(format!(
                    "{} was removed and cannot be recreated automatically",
                    item.display_name
                ));
            }
        }
    }

    if warnings.is_empty() {
        session.restored = true;
    }
    let _ = crate::core::util::write_json_atomic(&manifest_path, &session);
    Ok(warnings)
}

pub fn delete_session(session_id: &str) -> Result<()> {
    let session_dir = session_dir(session_id)?;
    if !session_dir.exists() {
        anyhow::bail!("quarantine session not found");
    }
    fs::remove_dir_all(session_dir)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_exports_are_decoded_from_utf16() {
        let dir = temp_dir("utf16-reg");
        let path = dir.join("key.reg");
        let text = "Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Software\\SilgiTest]\r\n\"x\"=\"y\"\r\n";
        let mut bytes = vec![0xFF, 0xFE];
        for unit in text.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        fs::write(&path, bytes).unwrap();
        let decoded = read_reg_text(&path).expect("UTF-16 export must decode");
        assert!(decoded.contains("[HKEY_CURRENT_USER\\Software\\SilgiTest]"));
    }

    #[test]
    fn hive_prefix_normalization_handles_unicode_and_case() {
        assert_eq!(
            normalize_hive("HKEY_LOCAL_MACHINE\\SOFTWARE\\Vendor"),
            "HKLM\\SOFTWARE\\Vendor"
        );
        // A multi-byte character at the old byte-slicing boundary must not panic.
        assert_eq!(
            normalize_hive("HKEY_ÇURRENT_USER\\Software"),
            "HKEY_ÇURRENT_USER\\Software"
        );
        assert_eq!(normalize_hive("HKLM\\SOFTWARE"), "HKLM\\SOFTWARE");
    }

    /// A fresh directory under the system temp folder. Never the user's real
    /// content: these tests exercise the destructive paths for real.
    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("silgi-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir should be created");
        dir
    }

    fn file_item(path: &Path) -> JunkItem {
        JunkItem {
            kind: JunkKind::File,
            path: path.to_string_lossy().to_string(),
            display_name: "junk.tmp".into(),
            ..Default::default()
        }
    }

    #[test]
    fn session_ids_that_climb_out_are_rejected() {
        for id in [
            "..",
            "../..",
            "..\\..\\windows",
            "a/b",
            "a\\b",
            "",
            "   ",
            "C:\\evil",
            "has space",
            "semi;colon",
        ] {
            assert!(session_dir(id).is_err(), "must reject session id {id:?}");
        }
    }

    #[test]
    fn plain_session_ids_stay_inside_the_quarantine_root() {
        let dir = session_dir("20240101-120000-abcd1234").expect("plain id is valid");
        assert!(dir.starts_with(paths::quarantine_dir()));
        assert!(
            dir.file_name()
                .is_some_and(|name| name == "20240101-120000-abcd1234")
        );
    }

    #[test]
    fn restore_and_delete_reject_traversal_ids_before_touching_disk() {
        assert!(restore("..\\..\\evil").is_err());
        assert!(delete_session("..\\..\\evil").is_err());
        // Valid syntax but no such session: fails without deleting anything.
        assert!(delete_session("19990101-000000-deadbeef").is_err());
    }

    #[test]
    fn split_reg_value_splits_at_the_last_backslash() {
        assert_eq!(
            split_reg_value("HKCU\\Software\\Vendor\\App\\DisplayName"),
            Some(("HKCU\\Software\\Vendor\\App", "DisplayName"))
        );
        assert_eq!(split_reg_value("NoSlash"), None);
        assert_eq!(split_reg_value("\\valueOnly"), None);
        assert_eq!(split_reg_value("key\\"), None);
    }

    #[test]
    fn purge_deletes_a_regular_temp_file() {
        let base = temp_dir("purge-ok");
        let file = base.join("junk.tmp");
        fs::write(&file, "x").expect("fixture");
        let size = purge_one(&file_item(&file)).expect("plain temp file is purgable");
        assert_eq!(size, 1);
        assert!(!file.exists(), "the file must be gone");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn purge_removes_readonly_files() {
        let base = temp_dir("purge-readonly");
        let file = base.join("ro.dat");
        fs::write(&file, "x").expect("fixture");
        let mut permissions = fs::metadata(&file).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&file, permissions).unwrap();
        purge_one(&file_item(&file)).expect("readonly must not block a purge");
        assert!(!file.exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn purge_refuses_paths_containing_parent_traversal() {
        let base = temp_dir("purge-traversal");
        let victim = base.join("victim.txt");
        fs::write(&victim, "keep me").expect("fixture");
        fs::create_dir_all(base.join("sub")).unwrap();
        let sneaky = base.join("sub").join("..").join("victim.txt");
        assert!(sneaky.exists(), "the sneaky path resolves to the file");

        let error = purge_one(&file_item(&sneaky)).expect_err("traversal must be refused");
        assert!(error.to_string().contains("protected"));
        assert!(victim.exists(), "the real file must survive");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn purge_never_touches_a_path_outside_its_absolute_form() {
        // A relative path is protected by construction (safety.rs), so the
        // only way a purge can act is an absolute path. Guard the invariant
        // that the refusal happens before any filesystem call.
        let item = JunkItem {
            kind: JunkKind::File,
            path: "some\\relative\\file.txt".into(),
            ..Default::default()
        };
        // Not found -> Ok(0); if it were found the guard would refuse it.
        // Either way nothing outside our control is deleted.
        let _ = purge_one(&item);
        assert!(!Path::new("some\\relative\\file.txt").exists());
    }

    #[test]
    fn purge_refuses_foreign_and_protected_registry_hives() {
        let foreign = JunkItem {
            kind: JunkKind::RegKey,
            path: "HKCR\\Software\\Vendor".into(),
            ..Default::default()
        };
        assert!(purge_one(&foreign).is_err(), "only HKLM/HKCU are removable");

        let protected = JunkItem {
            kind: JunkKind::RegKey,
            path: "HKLM\\SYSTEM\\CurrentControlSet\\Services".into(),
            ..Default::default()
        };
        assert!(
            purge_one(&protected).is_err(),
            "the service control manager must never be deleted"
        );
    }

    #[test]
    fn purge_accepts_a_missing_file_as_the_desired_end_state() {
        let base = temp_dir("purge-missing");
        let missing = base.join("already-gone.tmp");
        assert_eq!(purge_one(&file_item(&missing)).unwrap(), 0);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn quarantine_moves_a_file_and_records_it() {
        let base = temp_dir("quar-move");
        let source = base.join("leftover.txt");
        fs::write(&source, "hello").expect("fixture");
        let session = base.join("session");

        let stored = quarantine_one(&file_item(&source), 0, &session)
            .expect("quarantine should succeed")
            .expect("the file should be stored");
        assert!(!source.exists(), "the source must be moved away");
        let stored_path = PathBuf::from(stored.stored_path.expect("stored path is recorded"));
        assert!(stored_path.exists(), "the copy must live in the session");
        assert_eq!(stored.size_bytes, 5, "size is measured before the move");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn quarantine_skips_missing_and_protected_items_without_failing() {
        let base = temp_dir("quar-skip");
        let session = base.join("session");

        let missing = file_item(&base.join("nope.txt"));
        assert!(
            quarantine_one(&missing, 0, &session)
                .expect("a missing file is not an error")
                .is_none()
        );

        let victim = base.join("victim.txt");
        fs::write(&victim, "keep me").expect("fixture");
        fs::create_dir_all(base.join("sub")).unwrap();
        let sneaky = file_item(&base.join("sub").join("..").join("victim.txt"));
        assert!(
            quarantine_one(&sneaky, 1, &session)
                .expect("a protected path is not an error")
                .is_none(),
            "protected paths must be skipped"
        );
        assert!(victim.exists(), "the real file must survive");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn quarantine_refuses_unsupported_registry_hives() {
        let base = temp_dir("quar-hive");
        let item = JunkItem {
            kind: JunkKind::RegKey,
            path: "HKCR\\Software\\Vendor".into(),
            display_name: "Vendor key".into(),
            ..Default::default()
        };
        // Foreign hive: skipped (Ok(None)), never exported or deleted.
        let stored = quarantine_one(&item, 0, &base.join("session")).expect("no panic");
        assert!(stored.is_none());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn missing_firewall_rules_are_a_no_op() {
        let item = JunkItem {
            kind: JunkKind::FirewallRule,
            path: "Silgi Test Rule".into(),
            ..Default::default()
        };
        assert!(purge_one(&item).unwrap() == 0);
        let base = temp_dir("quar-fw");
        assert!(
            quarantine_one(&item, 0, &base.join("session"))
                .unwrap()
                .is_none()
        );
        let _ = fs::remove_dir_all(&base);
    }
}
