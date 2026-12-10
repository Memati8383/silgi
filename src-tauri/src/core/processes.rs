use crate::core::util::powershell_json;
use serde::Deserialize;

/// Processes whose executable lives inside the install folder. These are the
/// ones most likely to hold file locks when the uninstaller runs, so the UI
/// can offer to close them first instead of failing halfway through.
#[derive(Deserialize, Clone)]
#[serde(rename_all = "PascalCase")]
struct RawProcess {
    process_id: u32,
    name: String,
    executable_path: Option<String>,
}

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RunningProcess {
    pub pid: u32,
    pub name: String,
    pub path: Option<String>,
}

pub fn processes_in_folder(folder: &str) -> Vec<RunningProcess> {
    if folder.trim().is_empty() {
        return Vec::new();
    }
    let script = r#"@(Get-CimInstance Win32_Process | Select-Object ProcessId,Name,ExecutablePath) | ConvertTo-Json -Compress"#;
    let Ok(processes) = powershell_json::<Vec<RawProcess>>(script) else {
        return Vec::new();
    };
    let needle = folder.trim_end_matches('\\').to_ascii_lowercase();
    processes
        .into_iter()
        .filter(|process| {
            process
                .executable_path
                .as_deref()
                .map(|path| {
                    path.to_ascii_lowercase()
                        .starts_with(&(needle.clone() + "\\"))
                })
                .unwrap_or(false)
        })
        .map(|process| RunningProcess {
            pid: process.process_id,
            name: process.name,
            path: process.executable_path,
        })
        .collect()
}

pub fn close_process(pid: u32) -> Result<(), String> {
    // Exit code, not output text: "Access is denied" is localized, so a
    // substring check reported a failed kill as success on non-English
    // Windows. taskkill returns non-zero for "no such process" and for
    // access denied; both are real failures the user must see.
    let (code, output) = crate::core::util::run_capture_code(
        "taskkill.exe",
        &["/PID", &pid.to_string(), "/T", "/F"],
    )
    .map_err(|error| error.to_string())?;
    if code != 0 {
        let detail = output.trim();
        return Err(if detail.is_empty() {
            format!("Süreç kapatılamadı (kod {code}).")
        } else {
            format!("Süreç kapatılamadı: {detail}")
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_folder_matches_nothing() {
        assert!(processes_in_folder("").is_empty());
        assert!(processes_in_folder("   ").is_empty());
    }

    #[test]
    fn killing_a_process_reports_failure_by_exit_code() {
        // A child we own: the first kill succeeds, the second must fail. The
        // "no such process" message is localized, so only the exit code can
        // tell the two apart — which is exactly what the substring check used
        // to get wrong.
        let mut child = std::process::Command::new("cmd.exe")
            .args(["/c", "ping", "-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("should spawn a helper process");
        let pid = child.id();

        let first = close_process(pid);
        let _ = child.wait();
        assert!(
            first.is_ok(),
            "killing our own child should work: {first:?}"
        );

        let second = close_process(pid);
        assert!(
            second.is_err(),
            "a process that is already gone must report failure"
        );
    }
}
