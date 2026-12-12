use crate::core::i18n;
use crate::core::inventory;
use crate::core::junk;
use crate::core::models::{
    AppEntry, Confidence, InstallerKind, JunkItem, JunkKind, ProgressEvent, Settings,
    UninstallMethod, UninstallOptions, UninstallPlan, UninstallResult,
};
use crate::core::util::{run_capture_code_timeout, run_command_line, short_hash};
use anyhow::{Context, Result};
use regex::Regex;
use std::path::PathBuf;
use std::time::Duration;

/// True when `command` contains `switch` as a standalone argument. A plain
/// `contains("/s")` also matches `C:/setup/setup.exe`, which made Silgi think an
/// installer was already silent and skip the NSIS/Inno switches.
fn switch_at_boundary(lower: &str, switch: &str) -> bool {
    lower.match_indices(switch).any(|(index, _)| {
        let before = lower[..index].chars().next_back();
        let after = lower[index + switch.len()..].chars().next();
        before.is_none_or(|c| c.is_whitespace() || c == '"' || c == '\'')
            && after.is_none_or(|c| c.is_whitespace() || c == '"' || c == '\'' || c == ',')
    })
}

fn add_silent_switches(command: &str, installer: InstallerKind) -> String {
    let lower = command.to_ascii_lowercase();
    let already_silent = ["/s", "/silent", "/verysilent", "/qn", "/quiet"]
        .iter()
        .any(|switch| switch_at_boundary(&lower, switch));
    if already_silent {
        return command.to_string();
    }
    match installer {
        InstallerKind::Inno => format!("{command} /VERYSILENT /SUPPRESSMSGBOXES /NORESTART"),
        InstallerKind::Nsis => format!("{command} /S"),
        _ => command.to_string(),
    }
}

/// Rewrite `msiexec /i …` to `msiexec /x …` without touching unrelated `/i`
/// sequences in paths such as `C:/installer/setup.msi`.
fn msi_install_to_uninstall(command: &str) -> String {
    let expression = Regex::new(r#"(?i)(^|[\s"'])/i([\s{"']|$)"#).expect("static regex");
    expression.replace_all(command, "${1}/X${2}").into_owned()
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
            warnings.push(i18n::t(
                &settings.language,
                "Store paketinin tam adı eksik.",
            ));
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
                msi_install_to_uninstall(string)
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
        warnings.push(i18n::t(
            &settings.language,
            "Bu uygulama için kayıtlı kaldırıcı yok. Zorla temizliği kullanın.",
        ));
    }
    if app.is_protected {
        warnings.push(i18n::t(
            &settings.language,
            "Bu girdi Windows veya Silgi tarafından korumalı işaretlenmiş.",
        ));
    }
    if app.installer == InstallerKind::Unknown && method == UninstallMethod::Command && quiet {
        warnings.push(i18n::t(
            &settings.language,
            "Yükleyici türü bilinmiyor; sessiz anahtar çalışmayabilir.",
        ));
    }

    let leftovers = if settings.scan_leftovers {
        junk::scan_leftovers(app, all_apps, settings.deep_registry_scan)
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

fn emit_progress<F>(
    emit: &F,
    app_id: &str,
    stage: &str,
    message: &str,
    percent: f64,
    done: bool,
    error: Option<String>,
) where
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
    // `-ErrorAction Stop` makes a failure a terminating error, which PowerShell
    // reports as a non-zero exit code — the only language-independent signal.
    let (code, output) = crate::core::util::powershell_code(script)?;
    if code != 0 {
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
    let (code, output) = crate::core::util::powershell_code(&script)?;
    if code != 0 {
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
    let name = app.name.as_str();
    let script = format!(
        "$null = Disable-WindowsOptionalFeature -Online -FeatureName '{}' -NoRestart -ErrorAction Stop; 'ok'",
        name.replace('\'', "''")
    );
    let (code, output) = crate::core::util::powershell_code(&script)?;
    if code != 0 {
        anyhow::bail!("{}", output.trim());
    }
    Ok(output)
}

/// Remove an installed Windows update through the servicing stack, falling back
/// to `wusa.exe` when the KB is not exposed as a removable CBS package.
/// Returns `(exit_code, output)`; a timeout is reported as exit code `-1`.
pub fn remove_windows_update(kb: &str) -> Result<(i32, String)> {
    let script = format!(
        "$ErrorActionPreference='Stop';\
         $kb='{kb}';\
         $packages=@(Get-WindowsPackage -Online | Where-Object {{ $_.PackageName -like \"*$kb*\" -and $_.PackageState -eq 'Installed' }});\
         if ($packages.Count -eq 0) {{ exit 2 }};\
         foreach ($package in $packages) {{ $null = Remove-WindowsPackage -Online -PackageName $package.PackageName -NoRestart }};\
         'ok'"
    );
    let args = [
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &script,
    ];
    match run_capture_code_timeout("powershell.exe", &args, Duration::from_secs(600)) {
        Ok((2, _)) => {
            let command = format!("wusa.exe /uninstall /kb:{kb} /quiet /norestart");
            let outcome = run_command_line(&command, None, true, Duration::from_secs(600))?;
            Ok((
                if outcome.timed_out {
                    -1
                } else {
                    outcome.exit_code
                },
                outcome.output,
            ))
        }
        Ok(result) => Ok(result),
        Err(error) => Err(error),
    }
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

    let lang = crate::core::i18n::current();
    let message = |source: &str| crate::core::i18n::t(&lang, source);

    emit_progress(
        &emit,
        &app.id,
        "prepare",
        &message("Kaldırma hazırlanıyor…"),
        0.02,
        false,
        None,
    );

    if options.create_restore_point {
        emit_progress(
            &emit,
            &app.id,
            "restore_point",
            &message("Geri yükleme noktası oluşturuluyor…"),
            0.08,
            false,
            None,
        );
        if let Err(error) = create_restore_point() {
            result.log.push_str(&format!("Restore point: {error}\n"));
        }
    }

    let plan = build_plan(
        app,
        all_apps,
        &Settings {
            quiet_by_default: options.quiet,
            scan_leftovers: false,
            language: lang.clone(),
            ..Settings::default()
        },
    );

    let mut command_output = String::new();
    let mut exit_code = None;
    // Some methods (Windows feature, Windows update, Steam) have no registry
    // entry to verify, so they report the outcome through this override.
    let mut removed_override: Option<bool> = None;
    // A terminated uninstaller must never be classified as a success: the
    // timeout path returns exit code -1, and `exit_ok` below has to know that
    // the process was killed rather than finished.
    let mut timed_out = false;

    match plan.method {
        UninstallMethod::Store => {
            emit_progress(
                &emit,
                &app.id,
                "uninstall",
                &message("Microsoft Store paketi kaldırılıyor…"),
                0.2,
                false,
                None,
            );
            match run_store_removal(app) {
                Ok(output) => command_output.push_str(&output),
                Err(error) => {
                    result.status = "failed".into();
                    result.message = error.to_string();
                    emit_progress(
                        &emit,
                        &app.id,
                        "uninstall",
                        &result.message,
                        1.0,
                        true,
                        Some(result.message.clone()),
                    );
                    return result;
                }
            }
        }
        UninstallMethod::Steam => {
            let id = steam_app_id(app).unwrap_or_default();
            let url = format!("steam://uninstall/{id}");
            // Handing the request to Steam is only a success if Steam actually
            // accepted the URL; otherwise the game is still installed and the
            // UI must not drop the row.
            match crate::core::util::open_url(&url) {
                Ok(()) => {
                    result.status = "success".into();
                    result.message = message(
                        "Steam kaldırma isteği gönderildi. İşlemi Steam üzerinden tamamlayın.",
                    );
                    result.removed_entry = true;
                }
                Err(error) => {
                    result.status = "failed".into();
                    result.message = crate::core::i18n::tf(
                        &lang,
                        "Steam kaldırma isteği açılamadı: {}",
                        &[&error.to_string()],
                    );
                }
            }
            emit_progress(
                &emit,
                &app.id,
                "done",
                &result.message,
                1.0,
                true,
                (result.status == "failed").then(|| result.message.clone()),
            );
            return result;
        }
        UninstallMethod::WindowsFeature => {
            emit_progress(
                &emit,
                &app.id,
                "uninstall",
                &message("Windows özelliği devre dışı bırakılıyor…"),
                0.2,
                false,
                None,
            );
            match run_feature_removal(app) {
                Ok(output) => {
                    command_output.push_str(&output);
                    // `Disable-WindowsOptionalFeature` succeeded; there is no
                    // registry entry to check afterwards.
                    removed_override = Some(true);
                }
                Err(error) => {
                    result.status = "failed".into();
                    result.message = error.to_string();
                    emit_progress(
                        &emit,
                        &app.id,
                        "uninstall",
                        &result.message,
                        1.0,
                        true,
                        Some(result.message.clone()),
                    );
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
                .trim()
                .to_string();
            if kb.is_empty() || !kb.chars().all(|c| c.is_ascii_digit()) {
                result.status = "failed".to_string();
                result.message =
                    crate::core::i18n::tf(&lang, "Geçersiz KB kimliği: {}", &[&app.name]);
                emit_progress(
                    &emit,
                    &app.id,
                    "done",
                    &result.message,
                    1.0,
                    true,
                    Some(result.message.clone()),
                );
                return result;
            }
            emit_progress(
                &emit,
                &app.id,
                "uninstall",
                &message("Windows güncellemesi kaldırılıyor…"),
                0.2,
                false,
                None,
            );
            // `wusa.exe` only works for a shrinking set of updates on Windows
            // 10/11. Prefer the servicing stack (DISM) and fall back to wusa
            // when the KB is not exposed as a removable CBS package.
            match remove_windows_update(&kb) {
                Ok((code, output)) => {
                    exit_code = Some(code);
                    timed_out = code == -1;
                    command_output.push_str(&output);
                }
                Err(error) => {
                    result.message = error.to_string();
                    emit_progress(
                        &emit,
                        &app.id,
                        "uninstall",
                        &result.message,
                        1.0,
                        true,
                        Some(result.message.clone()),
                    );
                    return result;
                }
            }
        }
        UninstallMethod::None => {
            result.message = message(
                "Kayıtlı kaldırıcı yok. Kalıntıları inceledikten sonra zorla temizliği kullanın.",
            );
            result.leftovers = if options.scan_leftovers {
                junk::scan_leftovers(app, all_apps, options.deep_registry_scan)
            } else {
                Vec::new()
            };
            result.status = "no_uninstaller".into();
            emit_progress(&emit, &app.id, "done", &result.message, 1.0, true, None);
            return result;
        }
        _ => {
            let Some(command) = plan.command.as_deref() else {
                result.message = message("Kaldırma komutu eksik.");
                return result;
            };
            emit_progress(
                &emit,
                &app.id,
                "uninstall",
                &message("Uygulamanın kaldırıcısı çalıştırılıyor…"),
                0.2,
                false,
                None,
            );
            let workdir = app.install_location.as_deref().map(PathBuf::from);
            match run_command_line(
                command,
                workdir.as_deref(),
                options.quiet,
                Duration::from_secs(900),
            ) {
                Ok(outcome) => {
                    exit_code = Some(outcome.exit_code);
                    timed_out = outcome.timed_out;
                    command_output.push_str(&outcome.output);
                    if outcome.timed_out {
                        result.log.push_str(&message(
                            "Kaldırıcı zaman aşımına uğradı ve sonlandırıldı.\n",
                        ));
                    }
                }
                Err(error) => {
                    result.message = error.to_string();
                    emit_progress(
                        &emit,
                        &app.id,
                        "uninstall",
                        &result.message,
                        1.0,
                        true,
                        Some(result.message.clone()),
                    );
                    return result;
                }
            }
        }
    }

    // A killed process reports -1; treat any timeout as failure regardless of
    // the exit code so the result is never "success: exited with code 0".
    let exit_ok = !timed_out
        && exit_code
            .map(|code| code == 0 || code == 3010 || code == 1641)
            .unwrap_or(true);

    emit_progress(
        &emit,
        &app.id,
        "verify",
        &message("Kaldırma doğrulanıyor…"),
        0.7,
        false,
        None,
    );
    let mut removed = !registry_entry_exists(app);
    if app.source == crate::core::models::AppSource::Store
        && let Some(family) = app.package_family_name.as_deref()
    {
        removed = !store_package_present(family);
    }
    if app.is_update {
        // No registry entry exists for a hotfix; the servicing stack exit code
        // is the only signal.
        removed = exit_ok;
    }
    if let Some(override_value) = removed_override {
        removed = override_value;
    }

    let leftovers = if options.scan_leftovers {
        emit_progress(
            &emit,
            &app.id,
            "scan",
            &message("Kalıntılar taranıyor…"),
            0.82,
            false,
            None,
        );
        let mut items = junk::scan_leftovers(app, all_apps, options.deep_registry_scan);
        if !removed && let Some(path) = app.registry_path.as_deref() {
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
                reason: "Kaldırıcı kendi kayıt defteri girdisini silmedi.".into(),
            });
        }
        items
    } else {
        Vec::new()
    };

    result.exit_code = exit_code;
    result.removed_entry = removed;
    result.leftovers = leftovers.clone();
    result.reboot_required = exit_code == Some(3010)
        || exit_code == Some(1641)
        || command_output
            .to_ascii_lowercase()
            .contains("reboot required");

    if (options.remove_leftovers || options.purge_leftovers) && !leftovers.is_empty() {
        let purge = options.purge_leftovers;
        emit_progress(
            &emit,
            &app.id,
            "cleanup",
            &message(if purge {
                "Kalıntılar kalıcı olarak siliniyor…"
            } else {
                "Kalıntılar karantinaya taşınıyor…"
            }),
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
        result.message = message("Uygulama kaldırıldı.");
    } else if removed && !exit_ok {
        result.status = "partial".into();
        result.message = crate::core::i18n::tf(
            &lang,
            "Kayıt girdisi kaldırıldı ancak kaldırıcı {} koduyla çıktı.",
            &[&exit_code.unwrap_or(-1).to_string()],
        );
    } else if !removed && exit_ok {
        result.status = "partial".into();
        result.message = message("Kaldırıcı tamamlandı ancak uygulama hâlâ kayıtlı.");
    } else {
        result.status = "failed".into();
        result.message = crate::core::i18n::tf(
            &lang,
            "Kaldırıcı {} çıkış koduyla başarısız oldu.",
            &[&exit_code.unwrap_or(-1).to_string()],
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Leftover scanning hits the registry and disk; the plan tests only care
    /// about how a command is built, so it stays off.
    fn quiet_settings() -> Settings {
        Settings {
            scan_leftovers: false,
            ..Settings::default()
        }
    }

    fn app(installer: InstallerKind) -> AppEntry {
        AppEntry {
            id: "test-app".into(),
            name: "Test App".into(),
            installer,
            ..Default::default()
        }
    }

    #[test]
    fn silent_switches_are_not_duplicated() {
        assert_eq!(
            add_silent_switches("setup.exe", InstallerKind::Inno),
            "setup.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART"
        );
        assert_eq!(
            add_silent_switches("setup.exe", InstallerKind::Nsis),
            "setup.exe /S"
        );
        // Already silent: left alone.
        assert_eq!(
            add_silent_switches("setup.exe /S", InstallerKind::Nsis),
            "setup.exe /S"
        );
        assert_eq!(
            add_silent_switches("setup.exe /VERYSILENT", InstallerKind::Inno),
            "setup.exe /VERYSILENT"
        );
        assert_eq!(
            add_silent_switches("setup.exe /qn", InstallerKind::Msi),
            "setup.exe /qn"
        );
        // A path segment that merely starts with "/s" is not a switch.
        assert_eq!(
            add_silent_switches("C:/setup/setup.exe", InstallerKind::Nsis),
            "C:/setup/setup.exe /S"
        );
        // Unknown installer type: never guess a switch.
        assert_eq!(
            add_silent_switches("setup.exe", InstallerKind::Unknown),
            "setup.exe"
        );
    }

    #[test]
    fn msi_command_targets_the_product_code() {
        assert_eq!(
            msi_command("{GUID-1234}", true),
            "msiexec.exe /x {GUID-1234} /qn /norestart"
        );
        assert_eq!(
            msi_command("{GUID-1234}", false),
            "msiexec.exe /x {GUID-1234} /qb /norestart"
        );
    }

    #[test]
    fn msi_conversion_does_not_rewrite_slashes_inside_paths() {
        assert_eq!(
            msi_install_to_uninstall(r#"msiexec.exe /i "C:/installer/setup.msi" /qn"#),
            r#"msiexec.exe /X "C:/installer/setup.msi" /qn"#
        );
        assert_eq!(
            msi_install_to_uninstall("msiexec.exe /i{C0000000-0000-0000-0000-000000000000}"),
            "msiexec.exe /X{C0000000-0000-0000-0000-000000000000}"
        );
    }

    #[test]
    fn app_without_uninstaller_plans_force_cleanup() {
        let plan = build_plan(&app(InstallerKind::Unknown), &[], &quiet_settings());
        assert_eq!(plan.method, UninstallMethod::None);
        assert!(plan.command.is_none());
        assert!(
            plan.warnings.iter().any(|w| w.contains("Zorla temizliği")),
            "the user must be told there is no uninstaller: {:?}",
            plan.warnings
        );
    }

    #[test]
    fn protected_apps_carry_a_warning() {
        let mut target = app(InstallerKind::Inno);
        target.is_protected = true;
        target.uninstall_string = Some("setup.exe".into());
        let plan = build_plan(&target, &[], &quiet_settings());
        assert!(
            plan.warnings.iter().any(|w| w.contains("korumalı")),
            "protected entries must be flagged: {:?}",
            plan.warnings
        );
    }

    #[test]
    fn msi_without_product_code_falls_back_to_the_uninstall_string() {
        let mut target = app(InstallerKind::Msi);
        target.uninstall_string = Some("msiexec.exe /I{GUID} /qn".into());
        let plan = build_plan(&target, &[], &quiet_settings());
        assert_eq!(plan.method, UninstallMethod::Command);
        let command = plan.command.expect("a command must be built");
        // /I would reinstall; it must be rewritten to /X.
        assert!(!command.contains("/I{"), "install switch leaked: {command}");
        assert!(
            command.to_ascii_lowercase().contains("/x{"),
            "expected /x: {command}"
        );
    }

    #[test]
    fn non_quiet_plans_keep_the_original_command() {
        let mut target = app(InstallerKind::Inno);
        target.uninstall_string = Some("setup.exe".into());
        let settings = Settings {
            quiet_by_default: false,
            scan_leftovers: false,
            ..Settings::default()
        };
        let plan = build_plan(&target, &[], &settings);
        assert_eq!(plan.command.as_deref(), Some("setup.exe"));
    }

    #[test]
    fn quiet_prefers_the_vendor_quiet_string() {
        let mut target = app(InstallerKind::Unknown);
        target.uninstall_string = Some("setup.exe".into());
        target.quiet_uninstall_string = Some("setup.exe --quiet".into());
        let plan = build_plan(&target, &[], &quiet_settings());
        assert_eq!(plan.command.as_deref(), Some("setup.exe --quiet"));
    }

    #[test]
    fn steam_apps_plan_a_steam_protocol_command() {
        let mut target = app(InstallerKind::Steam);
        target.source = crate::core::models::AppSource::Steam;
        target.id = "steam:12345".into();
        let plan = build_plan(&target, &[], &quiet_settings());
        assert_eq!(plan.method, UninstallMethod::Steam);
        assert!(
            plan.command
                .as_deref()
                .is_some_and(|c| c.contains("steam://uninstall/12345"))
        );
    }
}
