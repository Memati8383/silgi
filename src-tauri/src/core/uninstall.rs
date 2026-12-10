use crate::core::inventory;
use crate::core::junk;
use crate::core::models::{
    AppEntry, Confidence, InstallerKind, JunkItem, JunkKind, ProgressEvent, Settings,
    UninstallMethod, UninstallOptions, UninstallPlan, UninstallResult,
};
use crate::core::util::{run_command_line, short_hash};
use anyhow::{Context, Result};
use std::path::PathBuf;
use std::time::Duration;

fn add_silent_switches(command: &str, installer: InstallerKind) -> String {
    let lower = command.to_ascii_lowercase();
    let already_silent = lower.contains("/s")
        || lower.contains("/silent")
        || lower.contains("/verysilent")
        || lower.contains("/qn")
        || lower.contains("/quiet");
    if already_silent {
        return command.to_string();
    }
    match installer {
        InstallerKind::Inno => format!("{command} /VERYSILENT /SUPPRESSMSGBOXES /NORESTART"),
        InstallerKind::Nsis => format!("{command} /S"),
        _ => command.to_string(),
    }
}

fn msi_command(product_code: &str, quiet: bool) -> String {
    if quiet {
        format!("msiexec.exe /x {product_code} /qn /norestart")
    } else {
        format!("msiexec.exe /x {product_code} /qb /norestart")
    }
}

fn steam_app_id(app: &AppEntry) -> Option<String> {
    app.id.strip_prefix("steam:").map(|v| v.to_string())
}

pub fn build_plan(app: &AppEntry, all_apps: &[AppEntry], settings: &Settings) -> UninstallPlan {
    let quiet = settings.quiet_by_default;
    let mut warnings = Vec::new();
    let mut method = UninstallMethod::None;
    let mut command = None;

    if app.source == crate::core::models::AppSource::Store {
        method = UninstallMethod::Store;
        if app.package_full_name.is_none() {
            warnings.push("Store package full name is missing".into());
        }
    } else if app.source == crate::core::models::AppSource::Steam {
        method = UninstallMethod::Steam;
        command = steam_app_id(app).map(|id| format!("start \"\" \"steam://uninstall/{id}\""));
    } else if app.source == crate::core::models::AppSource::Scoop {
        method = UninstallMethod::Scoop;
        command = app.uninstall_string.clone();
    } else if app.source == crate::core::models::AppSource::Chocolatey {
        method = UninstallMethod::Chocolatey;
        command = app.uninstall_string.clone();
    } else if app.installer == InstallerKind::WindowsFeature {
        method = UninstallMethod::WindowsFeature;
        command = app.uninstall_string.clone();
    } else if app.is_update {
        method = UninstallMethod::WindowsUpdate;
        command = app.uninstall_string.clone();
    } else if app.installer == InstallerKind::Msi {
        if let Some(code) = app.product_code.as_deref() {
            method = UninstallMethod::Msi;
            command = Some(msi_command(code, quiet));
        } else if let Some(string) = app.uninstall_string.as_deref() {
            method = UninstallMethod::Command;
            let converted = if string.to_ascii_lowercase().contains("msiexec") {
                string
                    .replace("/I", "/X")
                    .replace("/i", "/x")
                    .to_string()
            } else {
                string.to_string()
            };
            command = Some(if quiet {
                add_silent_switches(&converted, app.installer)
            } else {
                converted
            });
        }
    } else if let Some(string) = app.uninstall_string.as_deref() {
        method = UninstallMethod::Command;
        let chosen = if quiet {
            app.quiet_uninstall_string
                .as_deref()
                .map(|v| v.to_string())
                .unwrap_or_else(|| add_silent_switches(string, app.installer))
        } else {
            string.to_string()
        };
        command = Some(chosen);
    }

    if command.is_none() && method == UninstallMethod::None {
        warnings.push("No uninstaller is registered for this application. Use force cleanup.".into());
    }
    if app.is_protected {
        warnings.push("This entry is marked protected by Windows or by Silgi.".into());
    }
    if app.installer == InstallerKind::Unknown && method == UninstallMethod::Command && quiet {
        warnings.push("The installer type is unknown; the silent switch may not work.".into());
    }

    let leftovers = if settings.scan_leftovers {
        junk::scan_leftovers(app, all_apps)
    } else {
        Vec::new()
    };

    UninstallPlan {
        app_id: app.id.clone(),
        app_name: app.name.clone(),
        method,
        command,
        requires_admin: true,
        quiet,
        warnings,
        leftovers,
    }
}

fn emit_progress<F>(emit: &F, app_id: &str, stage: &str, message: &str, percent: f64, done: bool, error: Option<String>)
where
    F: Fn(ProgressEvent),
{
    emit(ProgressEvent {
        app_id: app_id.to_string(),
        stage: stage.to_string(),
        message: message.to_string(),
        percent,
        done,
        error,
    });
}

fn create_restore_point() -> Result<()> {
    let script = r#"Checkpoint-Computer -Description 'Silgi uninstall' -RestorePointType 'MODIFY_SETTINGS' -ErrorAction Stop; 'ok'"#;
    let output = crate::core::util::powershell(script)?;
    if output.to_ascii_lowercase().contains("error") {
        anyhow::bail!("{output}");
    }
    Ok(())
}

fn registry_entry_exists(app: &AppEntry) -> bool {
    let Some(path) = app.registry_path.as_deref() else {
        return false;
    };
    let Some((hive, rest)) = path.split_once('\\') else {
        return false;
    };
    let root = match hive {
        "HKLM" => winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE),
        "HKCU" => winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER),
        _ => return false,
    };
    let flags = if app.source == crate::core::models::AppSource::Registry32 {
        winreg::enums::KEY_READ | winreg::enums::KEY_WOW64_32KEY
    } else {
        winreg::enums::KEY_READ | winreg::enums::KEY_WOW64_64KEY
    };
    root.open_subkey_with_flags(rest, flags).is_ok()
}

fn run_store_removal(app: &AppEntry) -> Result<String> {
    let full_name = app
        .package_full_name
        .as_deref()
        .context("missing package full name")?;
    let script = format!(
        "Remove-AppxPackage -Package '{}' -ErrorAction Stop; 'ok'",
        full_name.replace('\'', "''")
    );
    let output = crate::core::util::powershell(&script)?;
    if !output.to_ascii_lowercase().contains("ok")
        && !output.trim().is_empty()
    {
        anyhow::bail!("{output}");
    }
    Ok(output)
}

fn store_package_present(family: &str) -> bool {
    let script = format!(
        "@(Get-AppxPackage | Where-Object {{ $_.PackageFamilyName -eq '{}' }}).Count",
        family.replace('\'', "''")
    );
    crate::core::util::powershell(&script)
        .map(|text| text.trim() != "0" && !text.trim().is_empty())
        .unwrap_or(true)
}

fn run_feature_removal(app: &AppEntry) -> Result<String> {
    let name = app
        .name
        .as_str();
    let script = format!(
        "Disable-WindowsOptionalFeature -Online -FeatureName '{}' -NoRestart -ErrorAction Stop | Select-Object -ExpandProperty RestartNeeded",
        name.replace('\'', "''")
    );
    crate::core::util::powershell(&script)
}

pub fn run<F>(
    app: &AppEntry,
    all_apps: &[AppEntry],
    options: &UninstallOptions,
    emit: F,
) -> UninstallResult
where
    F: Fn(ProgressEvent),
{
    let mut result = UninstallResult {
        app_id: app.id.clone(),
        status: "failed".into(),
        exit_code: None,
        message: String::new(),
        log: String::new(),
        leftovers: Vec::new(),
        removed_entry: false,
        reboot_required: false,
        cancelled: false,
        quarantine_session: None,
        quarantine_count: 0,
        purged_count: 0,
        purged_bytes: 0,
    };

    emit_progress(&emit, &app.id, "prepare", "Preparing uninstall…", 0.02, false, None);

    if options.create_restore_point {
        emit_progress(&emit, &app.id, "restore_point", "Creating a restore point…", 0.08, false, None);
        if let Err(error) = create_restore_point() {
            result.log.push_str(&format!("Restore point: {error}\n"));
        }
    }

    let plan = build_plan(app, all_apps, &Settings {
        quiet_by_default: options.quiet,
        scan_leftovers: false,
        ..Settings::default()
    });

    let mut command_output = String::new();
    let mut exit_code = None;

    match plan.method {
        UninstallMethod::Store => {
            emit_progress(&emit, &app.id, "uninstall", "Removing Microsoft Store package…", 0.2, false, None);
            match run_store_removal(app) {
                Ok(output) => command_output.push_str(&output),
                Err(error) => {
                    result.message = error.to_string();
                    emit_progress(&emit, &app.id, "uninstall", &result.message, 1.0, true, Some(result.message.clone()));
                    return result;
                }
            }
        }
        UninstallMethod::Steam => {
            let id = steam_app_id(app).unwrap_or_default();
            let url = format!("steam://uninstall/{id}");
            let _ = crate::core::util::open_url(&url);
            result.status = "success".into();
            result.message = "Steam was asked to uninstall the game. Complete the removal in Steam.".into();
            result.removed_entry = true;
            emit_progress(&emit, &app.id, "done", &result.message, 1.0, true, None);
            return result;
        }
        UninstallMethod::WindowsFeature => {
            emit_progress(&emit, &app.id, "uninstall", "Disabling Windows feature…", 0.2, false, None);
            match run_feature_removal(app) {
                Ok(output) => command_output.push_str(&output),
                Err(error) => {
                    result.message = error.to_string();
                    emit_progress(&emit, &app.id, "uninstall", &result.message, 1.0, true, Some(result.message.clone()));
                    return result;
                }
            }
        }
        UninstallMethod::WindowsUpdate => {
            let kb = app
                .name
                .strip_prefix("KB")
                .or_else(|| app.name.strip_prefix("kb"))
                .unwrap_or(&app.name)
                .to_string();
            let command = format!("wusa.exe /uninstall /kb:{kb} /quiet /norestart");
            emit_progress(&emit, &app.id, "uninstall", "Removing Windows update…", 0.2, false, None);
            match run_command_line(&command, None, true, Duration::from_secs(600)) {
                Ok(outcome) => {
                    exit_code = Some(outcome.exit_code);
                    command_output.push_str(&outcome.output);
                }
                Err(error) => {
                    result.message = error.to_string();
                    emit_progress(&emit, &app.id, "uninstall", &result.message, 1.0, true, Some(result.message.clone()));
                    return result;
                }
            }
        }
        UninstallMethod::None => {
            result.message = "No uninstaller is registered. Use force cleanup after reviewing leftovers.".into();
            result.leftovers = if options.scan_leftovers {
                junk::scan_leftovers(app, all_apps)
            } else {
                Vec::new()
            };
            result.status = "no_uninstaller".into();
            emit_progress(&emit, &app.id, "done", &result.message, 1.0, true, None);
            return result;
        }
        _ => {
            let Some(command) = plan.command.as_deref() else {
                result.message = "Uninstall command is missing".into();
                return result;
            };
            emit_progress(&emit, &app.id, "uninstall", "Running the application's uninstaller…", 0.2, false, None);
            let workdir = app.install_location.as_deref().map(PathBuf::from);
            match run_command_line(
                command,
                workdir.as_deref(),
                options.quiet,
                Duration::from_secs(900),
            ) {
                Ok(outcome) => {
                    exit_code = Some(outcome.exit_code);
                    command_output.push_str(&outcome.output);
                    if outcome.timed_out {
                        result.log.push_str("The uninstaller timed out and was terminated.\n");
                    }
                }
                Err(error) => {
                    result.message = error.to_string();
                    emit_progress(&emit, &app.id, "uninstall", &result.message, 1.0, true, Some(result.message.clone()));
                    return result;
                }
            }
        }
    }

    emit_progress(&emit, &app.id, "verify", "Verifying the removal…", 0.7, false, None);
    let mut removed = !registry_entry_exists(app);
    if app.source == crate::core::models::AppSource::Store {
        if let Some(family) = app.package_family_name.as_deref() {
            removed = !store_package_present(family);
        }
    }

    let leftovers = if options.scan_leftovers {
        emit_progress(&emit, &app.id, "scan", "Scanning for leftovers…", 0.82, false, None);
        let mut items = junk::scan_leftovers(app, all_apps);
        if !removed {
            if let Some(path) = app.registry_path.as_deref() {
                items.push(JunkItem {
                    id: format!("junk:{}", short_hash(&format!("{}|uninstall-key", app.id))),
                    kind: JunkKind::RegKey,
                    path: path.to_string(),
                    display_name: app.name.clone(),
                    size_bytes: None,
                    evidence: "uninstall_key".into(),
                    confidence: Confidence::High,
                    selected: true,
                    protected: false,
                    reason: "The uninstaller did not remove its own registry entry".into(),
                });
            }
        }
        items
    } else {
        Vec::new()
    };

    let exit_ok = exit_code.map(|code| code == 0 || code == 3010 || code == 1641).unwrap_or(true);
    result.exit_code = exit_code;
    result.removed_entry = removed;
    result.leftovers = leftovers.clone();
    result.reboot_required = exit_code == Some(3010)
        || exit_code == Some(1641)
        || command_output.to_ascii_lowercase().contains("reboot required");

    if (options.remove_leftovers || options.purge_leftovers) && !leftovers.is_empty() {
        let purge = options.purge_leftovers;
        emit_progress(
            &emit,
            &app.id,
            "cleanup",
            if purge {
                "Deleting leftovers permanently…"
            } else {
                "Moving leftovers to quarantine…"
            },
            0.9,
            false,
            None,
        );
        // Quarantine is reversible, so an explicit "remove leftovers" choice
        // covers every safe item found, not only the high-confidence ones.
        let selected: Vec<JunkItem> = leftovers
            .iter()
            .filter(|item| !item.protected)
            .cloned()
            .collect();
        if !selected.is_empty() {
            if purge {
                let report = crate::core::quarantine::purge(app, &selected);
                result.purged_count = report.removed;
                result.purged_bytes = report.size_bytes;
                result.log.push_str(&format!(
                    "Permanently deleted {} leftovers ({} bytes).\n",
                    report.removed, report.size_bytes
                ));
                for failure in &report.failed {
                    result.log.push_str(&format!("Purge: {failure}\n"));
                }
            } else {
                match crate::core::quarantine::quarantine(app, &selected) {
                    Ok(session) => {
                        result.quarantine_session = Some(session.id.clone());
                        result.quarantine_count = session.item_count;
                        result.log.push_str(&format!(
                            "Quarantine session {} created with {} items.\n",
                            session.id, session.item_count
                        ));
                    }
                    Err(error) => result.log.push_str(&format!("Quarantine: {error}\n")),
                }
            }
        }
    }

    if removed && exit_ok {
        result.status = "success".into();
        result.message = "Application removed.".into();
    } else if removed && !exit_ok {
        result.status = "partial".into();
        result.message = format!(
            "The registry entry was removed but the uninstaller exited with code {}.",
            exit_code.unwrap_or(-1)
        );
    } else if !removed && exit_ok {
        result.status = "partial".into();
        result.message = "The uninstaller finished but the application is still registered.".into();
    } else {
        result.status = "failed".into();
        result.message = format!(
            "The uninstaller failed with exit code {}.",
            exit_code.unwrap_or(-1)
        );
    }
    result.log.push_str(&command_output);
    emit_progress(&emit, &app.id, "done", &result.message, 1.0, true, None);
    result
}

#[allow(dead_code)]
fn ensure_inventory() -> Vec<AppEntry> {
    inventory::list_apps(&Settings::default())
}
