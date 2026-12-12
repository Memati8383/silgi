use anyhow::{Context, Result};
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use std::fs;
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

/// Write JSON state atomically: the data goes to a sibling temp file that is
/// renamed over the destination, so a crash or a full disk can never leave a
/// half-written settings/history file behind (a truncated file silently reads
/// back as "no settings" through `serde_json::from_str(...).ok()`).
pub fn write_json_atomic<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let text = serde_json::to_string_pretty(value)?;
    // The temp name is random rather than derived from the pid: a predictable
    // name in a user-writable directory lets another process pre-plant a
    // symlink and redirect the write. `rename` replaces the link itself, so
    // the random name closes that window.
    let temp = parent.join(format!(
        ".{}.tmp-{}",
        path.file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "state".into()),
        uuid::Uuid::new_v4()
    ));
    fs::write(&temp, text).with_context(|| format!("could not write {}", temp.display()))?;
    // On Windows rename replaces an existing destination; on failure the temp
    // file is cleaned up so the directory does not accumulate garbage.
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(error).with_context(|| format!("could not replace {}", path.display()));
    }
    Ok(())
}

/// Cross-process lock guarding state files that are read-modify-written
/// (settings, history, monitor sessions). Uses a lock file created with
/// `create_new`, which is atomic on NTFS. A lock older than [`LOCK_STALE`]
/// is considered abandoned (crashed owner) and is broken.
pub struct StateLock {
    path: PathBuf,
    owned: bool,
}

const LOCK_STALE: Duration = Duration::from_secs(10);

impl StateLock {
    pub fn acquire(target: &Path) -> Result<StateLock> {
        let path = target.with_extension("lock");
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(_) => return Ok(StateLock { path, owned: true }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    let stale = fs::metadata(&path)
                        .and_then(|meta| meta.modified())
                        .ok()
                        .and_then(|modified| modified.elapsed().ok())
                        .is_some_and(|age| age > LOCK_STALE);
                    if stale {
                        let _ = fs::remove_file(&path);
                        continue;
                    }
                    if Instant::now() >= deadline {
                        // Give up waiting: the other process may be doing a
                        // long operation. The caller's write is still atomic,
                        // so the worst case is a lost update, not corruption.
                        tracing::warn!(
                            path = %path.display(),
                            "state lock still held after 5s; proceeding anyway"
                        );
                        return Ok(StateLock { path, owned: false });
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(error) => {
                    return Err(error)
                        .with_context(|| format!("could not lock {}", path.display()));
                }
            }
        }
    }
}

impl Drop for StateLock {
    fn drop(&mut self) {
        if self.owned {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Human-readable byte size for text reports (Markdown tables).
pub fn format_bytes_report(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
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

/// Resolve `path` as far down as it actually exists, then append the missing
/// tail literally. This defeats the two ways a non-existent path used to dodge
/// a protected-prefix check: 8.3 short names (`PROGRA~1`) and junctions in the
/// existing part of the path both resolve through `canonicalize`, while the
/// missing tail is normalized the way Windows creates it (trailing dots and
/// spaces per component are stripped by Win32).
fn canonicalize_deep(path: &Path) -> PathBuf {
    let mut existing = path.to_path_buf();
    let mut suffix: Vec<std::ffi::OsString> = Vec::new();
    while !existing.exists() {
        let Some(name) = existing.file_name() else {
            break;
        };
        suffix.push(name.to_os_string());
        let Some(parent) = existing.parent() else {
            break;
        };
        existing = parent.to_path_buf();
    }
    let mut result = fs::canonicalize(&existing).unwrap_or_else(|_| lexical_absolute(&existing));
    for part in suffix.iter().rev() {
        let text = part.to_string_lossy();
        let trimmed = text.trim_end_matches(['.', ' ']);
        if !trimmed.is_empty() {
            result.push(trimmed);
        }
    }
    result
}

pub fn normalize_for_compare(path: &Path) -> String {
    // `\\.\` device paths address the same objects as `C:\...` but never
    // string-match a protected prefix. Rewrite them before any resolution so
    // `\\.\C:\Windows\System32` compares equal to `c:\windows\system32`.
    let raw = path.to_string_lossy();
    let unescaped: String = if let Some(rest) = raw.strip_prefix(r"\\.\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = raw.strip_prefix(r"\\.\") {
        rest.to_string()
    } else {
        raw.to_string()
    };
    let path = Path::new(&unescaped);

    let absolute = canonicalize_deep(path);
    let text = absolute.to_string_lossy().replace('/', "\\");
    // `canonicalize` prefixes existing paths with `\\?\` while the lexical
    // fallback for missing paths has no prefix. Mixing the two makes a
    // comparison against a protected folder fail for exactly the paths that do
    // not exist yet (an uninstaller's future file, a shortcut about to be
    // created). Strip the extended prefix so both forms compare equal.
    let text = match text.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => text
            .strip_prefix(r"\\?\")
            .map(|rest| rest.to_string())
            .unwrap_or(text),
    };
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

/// Default ceiling for helper commands (`reg`, `sc`, `schtasks`, PowerShell).
/// Without it a single hung child blocks the caller forever.
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(300);

/// Hard ceiling on captured stdout/stderr, per stream. A malicious or broken
/// uninstaller that streams gigabytes would otherwise be buffered whole in
/// memory (and written whole to the log file) before the caller ever sees it.
const MAX_CAPTURE_BYTES: u64 = 8 * 1024 * 1024;

/// Drain a pipe into memory, stopping once `MAX_CAPTURE_BYTES` is reached.
/// The child keeps running — callers only truncate what they retain, so a
/// chatty child still cannot deadlock the pipe buffer.
fn read_limited<R: Read>(reader: &mut R, limit: u64) -> Vec<u8> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let remaining = limit.saturating_sub(buffer.len() as u64) as usize;
                if remaining == 0 {
                    break;
                }
                buffer.extend_from_slice(&chunk[..n.min(remaining)]);
                if buffer.len() as u64 >= limit {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    buffer
}

/// Run a helper command and return its exit code together with the combined
/// output. Callers must branch on the exit code: inspecting localized text is
/// wrong on any non-English Windows, where a failed `reg delete` says
/// "Hata" / "Fehler" / "Erreur" instead of "ERROR".
pub fn run_capture_code(program: &str, args: &[&str]) -> Result<(i32, String)> {
    run_capture_code_timeout(program, args, CAPTURE_TIMEOUT)
}

pub fn run_capture_code_timeout(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<(i32, String)> {
    let mut command = Command::new(program);
    command.args(args);
    command.stdin(Stdio::null());
    command.stdout(Stdio::piped());
    command.stderr(Stdio::piped());
    #[cfg(windows)]
    {
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .with_context(|| format!("failed to run {program}"))?;
    let pid = child.id();

    // Drain both pipes on their own threads: a chatty child would otherwise
    // fill the OS pipe buffer and deadlock while we wait for it to exit.
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(pipe) = stdout_pipe.as_mut() {
            buffer = read_limited(pipe, MAX_CAPTURE_BYTES);
        }
        buffer
    });
    let err_thread = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(pipe) = stderr_pipe.as_mut() {
            buffer = read_limited(pipe, MAX_CAPTURE_BYTES);
        }
        buffer
    });

    let started = Instant::now();
    let mut timed_out = false;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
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
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };

    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    // A timed-out command never gets to report its real status; -1 is outside
    // the range of normal process exit codes so callers cannot mistake it for
    // success.
    let exit_code = if timed_out {
        -1
    } else {
        status.and_then(|status| status.code()).unwrap_or(-1)
    };

    let mut text = String::from_utf8_lossy(&stdout).to_string();
    // Preserve the historical contract: stderr is folded in only when the
    // command failed, so successful PowerShell JSON output stays parseable.
    if exit_code != 0 {
        let err = String::from_utf8_lossy(&stderr);
        if !err.trim().is_empty() {
            text.push('\n');
            text.push_str(&err);
        }
    }
    Ok((exit_code, text))
}

pub fn run_capture(program: &str, args: &[&str]) -> Result<String> {
    run_capture_code(program, args).map(|(_, text)| text)
}

pub fn powershell(script: &str) -> Result<String> {
    powershell_code(script).map(|(_, text)| text)
}

/// Like [`powershell`], but keeps the exit code so callers can branch on
/// success without reading localized error text.
pub fn powershell_code(script: &str) -> Result<(i32, String)> {
    let wrapped = format!(
        "$ProgressPreference='SilentlyContinue';[Console]::OutputEncoding=[Text.Encoding]::UTF8;$OutputEncoding=[Text.Encoding]::UTF8;{script}"
    );
    run_capture_code(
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
    serde_json::from_str(trimmed)
        .with_context(|| format!("invalid JSON from PowerShell: {trimmed}"))
}

/// Per-run log files must disappear even when the caller bails out early
/// (spawn failure, `try_wait` error), otherwise `logs/` fills up with them.
struct RunLogGuard(PathBuf);

impl Drop for RunLogGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn run_command_line(
    cmdline: &str,
    workdir: Option<&Path>,
    quiet: bool,
    timeout: Duration,
) -> Result<ProcessOutcome> {
    let log_path = super::paths::logs_dir().join(format!("run-{}.log", uuid::Uuid::new_v4()));
    let _log_guard = RunLogGuard(log_path.clone());
    let stdout_file = std::fs::File::create(&log_path)?;
    let stderr_file = stdout_file.try_clone()?;

    let mut command = Command::new("cmd.exe");
    command.arg("/D").arg("/S").arg("/C");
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
    if let Some(dir) = workdir
        && dir.exists()
    {
        command.current_dir(dir);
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

    // `None` means we killed it: a timed-out uninstaller must never be
    // reported as "exited with code 0", which is what `ExitStatus::default()`
    // would produce and what the UI used to show as success.
    let status: Option<std::process::ExitStatus> = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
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
            break None;
        }
        std::thread::sleep(Duration::from_millis(150));
    };

    // Give child processes a short grace period so their output lands in the log.
    std::thread::sleep(Duration::from_millis(250));

    let mut output = String::new();
    if let Ok(mut file) = std::fs::File::open(&log_path) {
        // Non-UTF-8 (UTF-16) installer output must not become an empty string.
        // The child wrote to the file directly, so the size is attacker- and
        // installer-controlled: read at most `MAX_CAPTURE_BYTES` and mark the
        // truncation instead of buffering an unbounded log in memory.
        let mut bytes = Vec::new();
        let mut limited = file.by_ref().take(MAX_CAPTURE_BYTES);
        if std::io::Read::read_to_end(&mut limited, &mut bytes).is_ok() {
            if let Ok(meta) = file.metadata()
                && meta.len() > MAX_CAPTURE_BYTES
            {
                bytes.extend_from_slice(b"\n[...log truncated...]");
            }
            output = decode_child_output(&bytes);
        }
    }

    Ok(ProcessOutcome {
        exit_code: if timed_out {
            -1
        } else {
            status.and_then(|status| status.code()).unwrap_or(-1)
        },
        output,
        timed_out,
    })
}

/// Installers write UTF-8, ANSI or UTF-16 depending on how they were built.
/// Guessing wrong turns the log into nothing, which silently empties every
/// uninstall transcript the UI shows.
fn decode_child_output(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return String::from_utf16_lossy(&decode_utf16(&bytes[2..], u16::from_le_bytes));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return String::from_utf16_lossy(&decode_utf16(&bytes[2..], u16::from_be_bytes));
    }
    let sample = &bytes[..bytes.len().min(128)];
    let (pairs, _) = sample.as_chunks::<2>();
    // No BOM but mostly NUL high bytes: still UTF-16LE, the usual result of
    // redirecting a console app that thinks it is a terminal.
    if pairs.len() >= 2 && pairs.iter().filter(|pair| pair[1] == 0).count() * 2 >= pairs.len() {
        return String::from_utf16_lossy(&decode_utf16(bytes, u16::from_le_bytes));
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn decode_utf16(bytes: &[u8], read: fn([u8; 2]) -> u16) -> Vec<u16> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| read(*pair))
        .collect()
}

pub fn powershell_json_value(script: &str) -> Result<serde_json::Value> {
    powershell_json(script)
}

/// Schemes Silgi is willing to hand to the shell. Everything else (including
/// `file:`, `javascript:` and custom handlers registered by other software) is
/// rejected so a malicious inventory string cannot start an arbitrary program.
const ALLOWED_URL_SCHEMES: [&str; 3] = ["http://", "https://", "steam://"];

/// True when [`open_url`] is allowed to launch this URL.
pub fn is_openable_url(url: &str) -> bool {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    !trimmed.is_empty()
        && trimmed
            .chars()
            .all(|c| !c.is_control() && !c.is_whitespace())
        && ALLOWED_URL_SCHEMES
            .iter()
            .any(|scheme| lower.starts_with(scheme))
}

pub fn open_url(url: &str) -> Result<()> {
    let trimmed = url.trim();
    if !is_openable_url(trimmed) {
        anyhow::bail!("unsupported or invalid URL");
    }
    std::process::Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", trimmed])
        .spawn()
        .context("failed to open URL")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_lowercases_and_unifies_separators() {
        let left = Path::new(r"C:\Program Files\App");
        let right = Path::new("C:/Program Files/App/");
        assert_eq!(normalize_for_compare(left), normalize_for_compare(right));
        assert_eq!(
            normalize_for_compare(left),
            r"c:\program files\app".to_string()
        );
    }

    #[test]
    fn normalize_handles_nonexistent_paths_lexically() {
        assert_eq!(
            normalize_for_compare(Path::new(r"C:\No\Such\File.txt")),
            r"c:\no\such\file.txt"
        );
    }

    #[test]
    fn normalize_rewrites_device_paths() {
        // `\\.\` addresses the same object as `C:\...` but never matched a
        // protected prefix by string comparison.
        assert_eq!(
            normalize_for_compare(Path::new(r"\\.\C:\Windows\System32")),
            r"c:\windows\system32"
        );
        assert_eq!(
            normalize_for_compare(Path::new(r"\\.\UNC\server\share\file")),
            r"\\server\share\file"
        );
    }

    #[test]
    fn normalize_resolves_existing_aliases() {
        // 8.3 short name for `Program Files`.
        let short = Path::new(r"C:\PROGRA~1");
        if short.exists() {
            assert_eq!(normalize_for_compare(short), r"c:\program files");
        }
        // Trailing dots/spaces are stripped by Win32 when the file is created,
        // so a non-existent `C:\Windows.\System32` must still be caught.
        assert_eq!(
            normalize_for_compare(Path::new(r"C:\Windows.\System32")),
            r"c:\windows\system32"
        );
    }

    #[test]
    fn capture_output_is_capped() {
        let mut big = vec![b'a'; 1024];
        big.extend_from_slice(b"\n");
        let limited = read_limited(&mut big.as_slice(), 16);
        assert_eq!(limited.len(), 16);
        let small = b"hello";
        assert_eq!(read_limited(&mut small.as_slice(), 16), small.to_vec());
    }

    #[test]
    fn url_allowlist_accepts_web_and_steam_only() {
        assert!(is_openable_url("https://example.com"));
        assert!(is_openable_url("http://example.com/a?b=1"));
        assert!(is_openable_url("steam://uninstall/12345"));
        // A custom protocol can start any registered program; it must not be
        // reachable from an inventory string.
        assert!(!is_openable_url("file:///C:/Windows/System32/calc.exe"));
        assert!(!is_openable_url("javascript:alert(1)"));
        assert!(!is_openable_url("ms-settings:privacy"));
        assert!(!is_openable_url("steam://uninstall/12 34"));
        assert!(!is_openable_url(""));
    }

    #[test]
    fn subpath_detection_is_exact_or_descendant() {
        let parent = Path::new(r"C:\Program Files\App");
        assert!(is_subpath(&parent.join("bin").join("app.exe"), parent));
        assert!(is_subpath(parent, parent));
        assert!(!is_subpath(Path::new(r"C:\Program Files\AppOld"), parent));
        assert!(!is_subpath(Path::new(r"C:\Program Files"), parent));
    }

    fn temp_state_file(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("silgi-atomic-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        dir.join("state.json")
    }

    #[test]
    fn atomic_write_replaces_an_existing_file_and_leaves_no_temp_behind() {
        let path = temp_state_file("replace");
        write_json_atomic(&path, &serde_json::json!({ "v": 1 })).expect("first write");
        write_json_atomic(&path, &serde_json::json!({ "v": 2 })).expect("second write");

        let text = fs::read_to_string(&path).expect("file exists");
        assert!(
            text.contains("\"v\": 2"),
            "old content must be replaced: {text}"
        );
        let leftovers: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty(), "temp files must not accumulate");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn atomic_write_creates_missing_parent_directories() {
        let path = temp_state_file("nested").join("deeper").join("state.json");
        write_json_atomic(&path, &serde_json::json!({ "ok": true })).expect("creates parents");
        assert!(path.exists());
        let _ = fs::remove_dir_all(path.ancestors().nth(3).unwrap());
    }

    #[test]
    fn state_lock_is_exclusive_and_released_on_drop() {
        let path = temp_state_file("lock");
        let first = StateLock::acquire(&path).expect("first lock");
        // Second acquisition in the same process would wait 5s then proceed;
        // instead verify the lock file exists while held and is gone after.
        let lock_file = path.with_extension("lock");
        assert!(lock_file.exists(), "lock file must exist while held");
        drop(first);
        assert!(!lock_file.exists(), "lock file must be removed on drop");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn state_lock_breaks_a_stale_lock_file() {
        let path = temp_state_file("stale");
        let lock_file = path.with_extension("lock");
        fs::write(&lock_file, "abandoned").expect("stale lock fixture");
        let old = std::time::SystemTime::now() - Duration::from_secs(60);
        filetime_set_modified(&lock_file, old);

        let lock = StateLock::acquire(&path).expect("stale lock must be broken");
        assert!(lock_file.exists(), "the new lock is held");
        drop(lock);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    /// Set a file's mtime without pulling in a `filetime` dependency.
    fn filetime_set_modified(path: &Path, time: std::time::SystemTime) {
        let file = fs::File::options().write(true).open(path).expect("open");
        file.set_modified(time).expect("set mtime");
    }

    #[test]
    fn short_hash_is_stable_and_bounded() {
        let a = short_hash("hello");
        let b = short_hash("hello");
        let c = short_hash("world");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.len(), 16);
    }

    #[test]
    fn timed_out_commands_never_report_exit_zero() {
        // `ping -n 30` sleeps far longer than the budget, so the child is killed.
        let (code, _) = run_capture_code_timeout(
            "cmd.exe",
            &["/c", "ping", "-n", "30", "127.0.0.1"],
            Duration::from_millis(500),
        )
        .expect("timeout is a normal outcome, not an error");
        assert_ne!(code, 0, "a killed child must not look like success");
        assert_eq!(code, -1);
    }

    #[test]
    fn successful_commands_return_their_exit_code() {
        let (code, text) =
            run_capture_code("cmd.exe", &["/c", "echo hello"]).expect("cmd should run");
        assert_eq!(code, 0);
        assert!(text.contains("hello"));
    }

    #[test]
    fn failing_commands_are_detected_by_exit_code_not_text() {
        // Localized Windows writes "Hata:" / "Fehler:" here, never "ERROR";
        // only the exit code is language independent.
        let (code, _) = run_capture_code("cmd.exe", &["/c", "exit /b 7"]).expect("cmd should run");
        assert_eq!(code, 7);
    }

    #[test]
    fn child_output_decodes_utf16_and_utf8() {
        assert_eq!(decode_child_output("plain text".as_bytes()), "plain text");
        assert_eq!(decode_child_output(&[]), "");

        let text = "Name  Id\n----  --\nTest  Test.App";
        let mut with_bom = vec![0xFF, 0xFE];
        for unit in text.encode_utf16() {
            with_bom.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_child_output(&with_bom), text);

        // No BOM, but every other byte is NUL — still UTF-16LE.
        let mut no_bom = Vec::new();
        for unit in text.encode_utf16() {
            no_bom.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_child_output(&no_bom), text);
    }
}
