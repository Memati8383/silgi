use anyhow::{Context, Result};
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct ProcessOutcome {
    pub exit_code: i32,
    pub output: String,
    pub timed_out: bool,
}

pub fn now_iso() -> String {
    chrono::Local::now().to_rfc3339()
}

pub fn short_hash(value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(value.as_bytes());
    hex::encode(&hasher.finalize()[..8])
}

pub fn lexical_absolute(path: &Path) -> PathBuf {
    let mut base = if path.is_absolute() {
        PathBuf::new()
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    };
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => {
                base = PathBuf::from(prefix.as_os_str());
            }
            Component::RootDir => {
                base.push(std::path::MAIN_SEPARATOR.to_string());
            }
            Component::CurDir => {}
            Component::ParentDir => {
                base.pop();
            }
            Component::Normal(part) => base.push(part),
        }
    }
    base
}

pub fn normalize_for_compare(path: &Path) -> String {
    let absolute = if path.exists() {
        std::fs::canonicalize(path).unwrap_or_else(|_| lexical_absolute(path))
    } else {
        lexical_absolute(path)
    };
    let text = absolute.to_string_lossy().replace('/', "\\");
    text.trim_end_matches('\\').to_ascii_lowercase()
}

pub fn is_subpath(child: &Path, parent: &Path) -> bool {
    let child = normalize_for_compare(child);
    let parent = normalize_for_compare(parent);
    child == parent || child.starts_with(&(parent + "\\"))
}

pub fn dir_size(path: &Path) -> u64 {
    walkdir::WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| entry.metadata().ok())
        .filter(|meta| meta.is_file())
        .map(|meta| meta.len())
        .sum()
}

pub fn run_capture(program: &str, args: &[&str]) -> Result<String> {
    let mut command = Command::new(program);
    command.args(args);
    #[cfg(windows)]
    {
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command
        .output()
        .with_context(|| format!("failed to run {program}"))?;
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !stderr.trim().is_empty() {
            text.push_str("\n");
            text.push_str(&stderr);
        }
    }
    Ok(text)
}

pub fn powershell(script: &str) -> Result<String> {
    let wrapped = format!(
        "$ProgressPreference='SilentlyContinue';[Console]::OutputEncoding=[Text.Encoding]::UTF8;$OutputEncoding=[Text.Encoding]::UTF8;{script}"
    );
    run_capture(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &wrapped,
        ],
    )
}

pub fn powershell_json<T: DeserializeOwned>(script: &str) -> Result<T> {
    let text = powershell(script)?;
    let trimmed = text.trim().trim_start_matches('\u{feff}');
    if trimmed.is_empty() {
        anyhow::bail!("PowerShell returned no output");
    }
    serde_json::from_str(trimmed).with_context(|| format!("invalid JSON from PowerShell: {trimmed}"))
}

pub fn run_command_line(
    cmdline: &str,
    workdir: Option<&Path>,
    quiet: bool,
    timeout: Duration,
) -> Result<ProcessOutcome> {
    let log_path = super::paths::logs_dir().join(format!("run-{}.log", uuid::Uuid::new_v4()));
    let stdout_file = std::fs::File::create(&log_path)?;
    let stderr_file = stdout_file.try_clone()?;

    let mut command = Command::new("cmd.exe");
    command
        .arg("/D")
        .arg("/S")
        .arg("/C");
    // `cmd /S /C` strips exactly one leading and one trailing quote, so the
    // command line is passed through raw. Using `arg` here would make Rust
    // escape the embedded quotes and cmd would receive literal `\"`.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.raw_arg(format!("\"{cmdline}\""));
    }
    #[cfg(not(windows))]
    {
        command.arg(cmdline);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout_file))
        .stderr(Stdio::from(stderr_file));
    if let Some(dir) = workdir {
        if dir.exists() {
            command.current_dir(dir);
        }
    }
    #[cfg(windows)]
    {
        if quiet {
            command.creation_flags(CREATE_NO_WINDOW);
        } else {
            command.creation_flags(0x0000_0010); // CREATE_NEW_CONSOLE
        }
    }

    let mut child = command.spawn().context("failed to start uninstaller")?;
    let pid = child.id();
    let started = Instant::now();
    let mut timed_out = false;

    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() > timeout {
            timed_out = true;
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let _ = child.kill();
            let _ = child.wait();
            break std::process::ExitStatus::default();
        }
        std::thread::sleep(Duration::from_millis(150));
    };

    // Give child processes a short grace period so their output lands in the log.
    std::thread::sleep(Duration::from_millis(250));

    let mut output = String::new();
    if let Ok(mut file) = std::fs::File::open(&log_path) {
        let _ = file.read_to_string(&mut output);
    }
    let _ = std::fs::remove_file(&log_path);

    Ok(ProcessOutcome {
        exit_code: status.code().unwrap_or(-1),
        output,
        timed_out,
    })
}

pub fn powershell_json_value(script: &str) -> Result<serde_json::Value> {
    powershell_json(script)
}

pub fn open_url(url: &str) -> Result<()> {
    let _ = run_command_line(&format!("start \"\" \"{url}\""), None, true, Duration::from_secs(10))?;
    Ok(())
}
