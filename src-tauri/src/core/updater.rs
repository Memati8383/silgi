//! Self-update against GitHub Releases.
//!
//! Silgi ships as a single native executable, so there is no installer to
//! update. The flow is:
//!
//! 1. ask the GitHub Releases API for the latest tag and Windows asset,
//! 2. download it (verifying the SHA-256 digest when GitHub provides one),
//! 3. unpack a `.zip` with PowerShell when needed,
//! 4. hand off to a small PowerShell helper that waits for this process to
//!    exit, replaces the executable, and starts it again.
//!
//! Nothing is downloaded without an explicit user action unless the
//! `auto_update` setting is enabled, and even then only the version check is
//! automatic.

use crate::core::paths;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;

const REPO: &str = "Memati8383/silgi";
const MAX_DOWNLOAD_BYTES: u64 = 200 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct UpdateInfo {
    pub version: String,
    pub current_version: String,
    pub notes: String,
    pub asset_name: String,
    pub download_url: String,
    pub size: u64,
    pub digest: Option<String>,
    pub page_url: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn parse_version(value: &str) -> Vec<u64> {
    let trimmed = value.trim().trim_start_matches(['v', 'V']);
    let mut parts: Vec<u64> = trimmed
        .split(['.', '-', '+', ' '])
        .take(4)
        .map(|part| {
            part.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse()
                .unwrap_or(0)
        })
        .collect();
    while parts.len() < 4 {
        parts.push(0);
    }
    parts
}

/// True when `candidate` is strictly newer than `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    parse_version(candidate) > parse_version(current)
}

fn api_url() -> String {
    std::env::var("SILGI_UPDATE_API")
        .unwrap_or_else(|_| format!("https://api.github.com/repos/{REPO}/releases/latest"))
}

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(format!("Silgi-Updater/{}", current_version()))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|error| error.to_string())
}

/// Architecture spellings used by release assets: the workflow ships
/// `…-x86_64-pc-windows-msvc.exe`, while hand-made releases often say `x64`,
/// `amd64`, `arm64` or `aarch64`.
fn arch_matches(name: &str) -> bool {
    if cfg!(target_arch = "aarch64") {
        name.contains("aarch64") || name.contains("arm64")
    } else {
        name.contains("x86_64") || name.contains("x64") || name.contains("amd64")
    }
}

fn pick_asset(assets: &[Asset]) -> Option<&Asset> {
    // The release also contains the CLI; updating to it would replace the GUI
    // with a console binary, so only the app itself is ever a candidate.
    // A candidate whose name does not name this architecture is never used:
    // running an ARM64 build on x64 (or the reverse) fails at launch.
    assets.iter().find(|asset| {
        let lower = asset.name.to_ascii_lowercase();
        (lower.ends_with(".exe") || lower.ends_with(".zip"))
            && lower.contains("silgi")
            && !lower.contains("cli")
            && arch_matches(&lower)
    })
}

/// Query the latest release. `Ok(None)` means the project has no releases yet
/// (GitHub answers 404), which is not an error for a fresh repository.
pub fn check() -> Result<Option<UpdateInfo>, String> {
    let client = client()?;
    let response = client
        .get(api_url())
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|error| format!("{error}"))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let release: Release = response.json().map_err(|error| error.to_string())?;
    let Some(asset) = pick_asset(&release.assets) else {
        return Err("Sürümde bu mimariye uygun güncelleme paketi bulunamadı.".into());
    };
    let info = UpdateInfo {
        version: release.tag_name.trim_start_matches(['v', 'V']).to_string(),
        current_version: current_version().to_string(),
        notes: release
            .body
            .filter(|body| !body.trim().is_empty())
            .or(release.name)
            .unwrap_or_default(),
        asset_name: asset.name.clone(),
        download_url: asset.browser_download_url.clone(),
        size: asset.size,
        digest: asset.digest.clone(),
        page_url: release.html_url,
    };
    if is_newer(&info.version, current_version()) {
        Ok(Some(info))
    } else {
        Ok(None)
    }
}

fn updates_dir() -> PathBuf {
    let dir = paths::data_dir().join("updates");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn safe_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "silgi-update.exe".into()
    } else {
        cleaned
    }
}

fn powershell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn run_powershell(arguments: &str) -> Result<(), String> {
    let status = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            arguments,
        ])
        .status()
        .map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("PowerShell çıkış kodu {:?}", status.code()))
    }
}

fn find_executable(dir: &Path) -> Option<PathBuf> {
    let preferred = ["silgi-slint.exe", "silgi.exe"];
    let mut fallback = None;
    for entry in walkdir::WalkDir::new(dir)
        .max_depth(4)
        .into_iter()
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if !path
            .extension()
            .map(|ext| ext.eq_ignore_ascii_case("exe"))
            .unwrap_or(false)
        {
            continue;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if preferred.contains(&name.as_str()) {
            return Some(path.to_path_buf());
        }
        // An archive may contain helper executables; only a Silgi app binary
        // is an acceptable fallback, never the CLI or a random tool.
        if name.contains("silgi") && !name.contains("cli") {
            fallback.get_or_insert_with(|| path.to_path_buf());
        }
    }
    fallback
}

fn download(info: &UpdateInfo) -> Result<Vec<u8>, String> {
    if info.size > MAX_DOWNLOAD_BYTES {
        return Err("Güncelleme dosyası beklenenden büyük.".into());
    }
    let client = client()?;
    let response = client
        .get(&info.download_url)
        .send()
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?;
    if let Some(length) = response.content_length()
        && length > MAX_DOWNLOAD_BYTES
    {
        return Err("Güncelleme dosyası beklenenden büyük.".into());
    }
    let bytes = response.bytes().map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_DOWNLOAD_BYTES {
        return Err("Güncelleme dosyası beklenenden büyük.".into());
    }
    if let Some(expected) = info
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
    {
        let actual = hex::encode(Sha256::digest(&bytes));
        if !actual.eq_ignore_ascii_case(expected) {
            return Err("Güncelleme özeti doğrulanamadı.".into());
        }
    }
    Ok(bytes.to_vec())
}

fn prepare_executable(info: &UpdateInfo, bytes: &[u8]) -> Result<PathBuf, String> {
    let dir = updates_dir();
    let name = safe_file_name(&info.asset_name);
    let downloaded = dir.join(&name);
    std::fs::write(&downloaded, bytes).map_err(|error| error.to_string())?;

    let candidate = if name.to_ascii_lowercase().ends_with(".zip") {
        let extract = dir.join("extracted");
        let _ = std::fs::remove_dir_all(&extract);
        std::fs::create_dir_all(&extract).map_err(|error| error.to_string())?;
        run_powershell(&format!(
            "Expand-Archive -LiteralPath {} -DestinationPath {} -Force",
            powershell_quote(&downloaded.to_string_lossy()),
            powershell_quote(&extract.to_string_lossy())
        ))?;
        find_executable(&extract)
            .ok_or_else(|| "Arşivde Silgi çalıştırılabilir dosyası yok.".to_string())?
    } else {
        downloaded
    };

    let header = std::fs::read(&candidate).map_err(|error| error.to_string())?;
    if !header.starts_with(b"MZ") {
        return Err("İndirilen dosya geçerli bir Windows çalıştırılabilir dosyası değil.".into());
    }
    verify_authenticode(&candidate)?;
    let staged = dir.join("silgi-next.exe");
    std::fs::copy(&candidate, &staged).map_err(|error| error.to_string())?;
    Ok(staged)
}

/// Reject an executable whose Authenticode signature is present but broken.
/// `NotSigned` is accepted (release builds are not code-signed yet) and
/// `Valid` is obviously fine; a `HashMismatch` means the bytes changed after
/// signing, which is exactly the case an update must never install.
fn verify_authenticode(path: &Path) -> Result<(), String> {
    let quoted = powershell_quote(&path.to_string_lossy());
    let script = format!(
        "$sig = Get-AuthenticodeSignature -LiteralPath {quoted}; \
         if ($sig.Status -eq 'HashMismatch' -or $sig.Status -eq 'NotTrusted' -or $sig.Status -eq 'UnknownError') {{ exit 3 }}; exit 0"
    );
    let (code, output) = crate::core::util::powershell_code(&script)
        .map_err(|error| format!("İmza doğrulanamadı: {error}"))?;
    if code != 0 {
        return Err(format!(
            "İndirilen dosyanın imzası geçersiz: {}",
            output.trim()
        ));
    }
    Ok(())
}

/// Remove the backup left by the previous self-update. Called once at startup:
/// the old executable can only be deleted after the new one is known to run.
pub fn cleanup_after_update() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut backup = exe.as_os_str().to_os_string();
    backup.push(".old");
    let backup = PathBuf::from(backup);
    if backup.is_file() {
        let _ = std::fs::remove_file(&backup);
    }
    // The helper leaves the downloaded archive and the staged executable
    // behind; they are only useful until this process has started.
    let _ = std::fs::remove_dir_all(updates_dir());
}

fn write_helper() -> Result<PathBuf, String> {
    let path = updates_dir().join("apply-update.ps1");
    let script = r#"param(
    [int]$ProcessId,
    [string]$Source,
    [string]$Target,
    [string]$WorkDir
)
$ErrorActionPreference = "Stop"
try { Wait-Process -Id $ProcessId -Timeout 180 -ErrorAction SilentlyContinue } catch { }
Start-Sleep -Milliseconds 800
$backup = "$Target.old"
Copy-Item -LiteralPath $Target -Destination $backup -Force
try {
    Copy-Item -LiteralPath $Source -Destination $Target -Force
    Start-Process -FilePath $Target
} catch {
    Copy-Item -LiteralPath $backup -Destination $Target -Force
    Start-Process -FilePath $Target
    throw
}
Start-Sleep -Seconds 1
# The backup is intentionally kept: if the new build fails to start, the user
# still has a working executable. Silgi deletes it on its next successful run.
Remove-Item -LiteralPath $WorkDir -Recurse -Force -ErrorAction SilentlyContinue
"#;
    std::fs::write(&path, script).map_err(|error| error.to_string())?;
    Ok(path)
}

/// Download the update and launch the helper that swaps the executable.
/// The caller must exit the process afterwards.
pub fn install(info: &UpdateInfo) -> Result<(), String> {
    let bytes = download(info)?;
    let staged = prepare_executable(info, &bytes)?;
    let helper = write_helper()?;
    let target = std::env::current_exe().map_err(|error| error.to_string())?;
    let target = std::fs::canonicalize(&target).unwrap_or(target);
    let updates = updates_dir();

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&helper)
            .args(["-ProcessId", &std::process::id().to_string(), "-Source"])
            .arg(&staged)
            .arg("-Target")
            .arg(&target)
            .arg("-WorkDir")
            .arg(&updates)
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically_not_lexically() {
        assert!(is_newer("0.10.0", "0.9.0"));
        assert!(is_newer("v1.0.1", "1.0.0"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("0.9.9", "1.0.0"));
        assert!(is_newer("2.0", "1.99.99"));
    }

    #[test]
    fn asset_selection_prefers_the_current_architecture() {
        let assets = vec![
            Asset {
                name: "silgi-cli-aarch64-pc-windows-msvc.exe".into(),
                browser_download_url: "cli".into(),
                size: 1,
                digest: None,
            },
            Asset {
                name: "silgi-slint-x86_64-pc-windows-msvc.exe".into(),
                browser_download_url: "x".into(),
                size: 1,
                digest: None,
            },
            Asset {
                name: "silgi-slint-aarch64-pc-windows-msvc.exe".into(),
                browser_download_url: "y".into(),
                size: 1,
                digest: None,
            },
            Asset {
                name: "notes.txt".into(),
                browser_download_url: "z".into(),
                size: 1,
                digest: None,
            },
        ];
        let picked = pick_asset(&assets).unwrap();
        if cfg!(target_arch = "aarch64") {
            assert_eq!(picked.name, "silgi-slint-aarch64-pc-windows-msvc.exe");
        } else {
            assert_eq!(picked.name, "silgi-slint-x86_64-pc-windows-msvc.exe");
        }
    }

    #[test]
    fn asset_selection_never_falls_back_to_another_architecture() {
        let assets = vec![Asset {
            name: "Silgi-x64.exe".into(),
            browser_download_url: "x".into(),
            size: 1,
            digest: None,
        }];
        if cfg!(target_arch = "aarch64") {
            assert!(pick_asset(&assets).is_none());
        } else {
            assert_eq!(
                pick_asset(&assets).expect("x64 asset").name,
                "Silgi-x64.exe"
            );
        }

        let foreign = vec![Asset {
            name: if cfg!(target_arch = "aarch64") {
                "Silgi-x64.exe".into()
            } else {
                "Silgi-arm64.exe".into()
            },
            browser_download_url: "x".into(),
            size: 1,
            digest: None,
        }];
        assert!(pick_asset(&foreign).is_none());
    }

    #[test]
    fn unsafe_asset_names_are_sanitized() {
        assert_eq!(safe_file_name("a/b\\c.exe"), "a_b_c.exe");
        assert_eq!(safe_file_name(""), "silgi-update.exe");
    }
}
