use crate::core::leftover_rules;
use crate::core::models::{AppEntry, Confidence, JunkItem, JunkKind};
use crate::core::safety;
use crate::core::util::{dir_size, normalize_for_compare, short_hash};
use serde::Deserialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawService {
    name: String,
    display_name: Option<String>,
    path_name: Option<String>,
    start_mode: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawTask {
    task_name: String,
    task_path: Option<String>,
    actions: Option<String>,
}

struct Scanner<'a> {
    app: &'a AppEntry,
    all_apps: &'a [AppEntry],
    items: Vec<JunkItem>,
    seen: HashSet<String>,
}

impl<'a> Scanner<'a> {
    fn new(app: &'a AppEntry, all_apps: &'a [AppEntry]) -> Self {
        Self {
            app,
            all_apps,
            items: Vec::new(),
            seen: HashSet::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        kind: JunkKind,
        path: String,
        display_name: String,
        size_bytes: Option<u64>,
        evidence: &str,
        confidence: Confidence,
        reason: &str,
    ) {
        if path.trim().is_empty() {
            return;
        }
        let key = format!("{kind:?}:{}", path.to_ascii_lowercase());
        if !self.seen.insert(key) {
            return;
        }

        let protected = match kind {
            JunkKind::File | JunkKind::Dir => {
                safety::check_removable(Path::new(&path), self.all_apps, &self.app.id).is_err()
            }
            JunkKind::RegKey | JunkKind::RegValue => {
                safety::check_registry_removable(&path).is_err()
            }
            JunkKind::Shortcut => !is_safe_shortcut(Path::new(&path)),
            _ => false,
        };
        if protected {
            // Filesystem paths that fail the safety check are dropped entirely:
            // listing `C:\Windows` as a "protected leftover" only invites the
            // user to try. A protected registry key is listed but can never be
            // selected, so the UI can explain why it is being kept.
            if matches!(kind, JunkKind::RegKey | JunkKind::RegValue) {
                self.items.push(JunkItem {
                    id: format!(
                        "junk:{}",
                        short_hash(&format!("{}|{}|{}", self.app.id, kind as u8, path))
                    ),
                    kind,
                    path,
                    display_name,
                    size_bytes,
                    evidence: evidence.to_string(),
                    confidence,
                    selected: false,
                    protected: true,
                    reason: reason.to_string(),
                });
            }
            return;
        }

        self.items.push(JunkItem {
            id: format!(
                "junk:{}",
                short_hash(&format!("{}|{}|{}", self.app.id, kind as u8, path))
            ),
            kind,
            path,
            display_name,
            size_bytes,
            evidence: evidence.to_string(),
            confidence,
            selected: confidence == Confidence::High,
            protected: false,
            reason: reason.to_string(),
        });
    }
}

fn is_safe_shortcut(path: &Path) -> bool {
    let extension = path
        .extension()
        .map(|v| v.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if extension != "lnk" {
        return false;
    }
    let Some(name) = path.file_name() else {
        return false;
    };
    let _ = name;
    let normalized = normalize_for_compare(path);
    let start_roots = [
        crate::core::safety::roaming_app_data()
            .map(|p| p.join(r"Microsoft\Windows\Start Menu\Programs")),
        crate::core::safety::program_data()
            .map(|p| p.join(r"Microsoft\Windows\Start Menu\Programs")),
        dirs::desktop_dir(),
        crate::core::safety::env_path("PUBLIC").map(|p| p.join("Desktop")),
    ];
    start_roots
        .into_iter()
        .flatten()
        .any(|root| normalized.starts_with(&normalize_for_compare(&root)))
}

fn shortcut_contains(path: &Path, needle: &str) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let encoded: Vec<u8> = needle
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    if encoded.is_empty() || bytes.len() < encoded.len() {
        return false;
    }
    bytes.windows(encoded.len()).any(|window| window == encoded)
}

fn name_tokens(app: &AppEntry) -> Vec<String> {
    let mut tokens = Vec::new();
    let raw = app
        .name
        .split([' ', '-', '_', '(', ')', '[', ']', ',', '.'])
        .map(|v| v.trim().to_ascii_lowercase())
        .filter(|v| v.len() >= 4)
        .filter(|v| {
            !matches!(
                v.as_str(),
                "setup" | "free" | "pro" | "plus" | "version" | "update" | "system" | "microsoft"
            )
        });
    for token in raw {
        if !tokens.contains(&token) {
            tokens.push(token);
        }
    }
    // Curated aliases (for example "vscode" for Visual Studio Code) are
    // allowed to be shorter than four characters; they are matched exactly.
    for alias in leftover_rules::for_app(app).aliases {
        if alias.len() >= 3 && !tokens.contains(&alias) {
            tokens.push(alias);
        }
    }
    tokens
}

/// Legal-form words that carry no vendor identity. They are stripped only when
/// they are a separate token: a plain `replace("Inc", "")` used to turn
/// "Incredible Software" into "redible Software".
const LEGAL_SUFFIXES: &[&str] = &[
    "inc",
    "inc.",
    "llc",
    "l.l.c.",
    "ltd",
    "ltd.",
    "corp",
    "corp.",
    "corporation",
    "co",
    "co.",
    "gmbh",
    "ag",
    "sa",
    "s.a.",
    "s.a.s.",
    "sas",
    "ab",
    "oy",
    "bv",
    "nv",
    "srl",
    "s.r.l.",
    "pty",
    "limited",
    "company",
    "kg",
    "kft",
    "plc",
];

/// Words that describe a business rather than name it. A folder called
/// "Software" or "Technologies" is shared by many products.
const GENERIC_VENDOR_WORDS: &[&str] = &[
    "microsoft",
    "google",
    "apple",
    "publisher",
    "software",
    "systems",
    "technologies",
    "technology",
    "studio",
    "studios",
    "labs",
    "the",
    "and",
    "group",
    "holdings",
    "international",
    "global",
    "solutions",
    "services",
];

fn publisher_tokens(app: &AppEntry) -> Vec<String> {
    let Some(publisher) = app.publisher.as_deref() else {
        return Vec::new();
    };
    let mut result: Vec<String> = Vec::new();
    for part in publisher
        .split([' ', ',', '.', '(', ')', '-', '_', '/', '&'])
        .map(|value| value.trim().to_ascii_lowercase())
    {
        if part.len() < 4
            || LEGAL_SUFFIXES.contains(&part.as_str())
            || GENERIC_VENDOR_WORDS.contains(&part.as_str())
        {
            continue;
        }
        if !result.contains(&part) {
            result.push(part);
        }
    }
    // A multi-word publisher ("Some Vendor") is itself a useful pattern, but
    // it must not reintroduce a legal suffix or a generic word.
    let full = publisher
        .split([' ', ',', '.', '(', ')', '-', '_', '/', '&'])
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| {
            !value.is_empty()
                && !LEGAL_SUFFIXES.contains(&value.as_str())
                && !GENERIC_VENDOR_WORDS.contains(&value.as_str())
        })
        .collect::<Vec<_>>()
        .join(" ");
    if full.len() >= 4 && full.contains(' ') && !result.contains(&full) {
        result.push(full);
    }
    result
}

/// Folder names under AppData/ProgramData that belong to a vendor or to
/// Windows itself. They are shared by every product from that vendor, so a
/// single product uninstall must never offer them as a leftover.
const SHARED_DATA_FOLDERS: &[&str] = &[
    "microsoft",
    "windows",
    "google",
    "adobe",
    "apple",
    "nvidia",
    "intel",
    "mozilla",
    "oracle",
    "jetbrains",
    "unity",
    "epicgames",
    "ubisoft",
    "steam",
    "gogcom",
    "electronicarts",
    "battlenet",
    "blizzardentertainment",
    "riotgames",
    "commonfiles",
    "packages",
    "temp",
    "cache",
    "crashdumps",
    "programs",
    "connecteddevicesplatform",
    "d3dscache",
    "microsoftcorporation",
    "microsoftcorp",
];

fn is_shared_data_folder(name: &str) -> bool {
    let compacted = compact(name);
    SHARED_DATA_FOLDERS.contains(&compacted.as_str())
}

fn compact(value: &str) -> String {
    value
        .chars()
        .filter(|value| value.is_alphanumeric())
        .flat_map(|value| value.to_lowercase())
        .collect()
}

fn name_patterns(app: &AppEntry) -> Vec<String> {
    let mut patterns = name_tokens(app);
    let generic = [
        "app",
        "application",
        "agent",
        "client",
        "tool",
        "tools",
        "pro",
        "free",
        "setup",
        "desktop",
        "suite",
        "software",
        "helper",
        "service",
    ];
    let mut words: Vec<String> = app
        .name
        .split(|value: char| !value.is_alphanumeric())
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
        .collect();
    while words
        .last()
        .map(|value| generic.contains(&value.as_str()))
        .unwrap_or(false)
        && words.len() > 1
    {
        words.pop();
    }
    let joined = words.join("");
    if joined.len() >= 5 && !patterns.contains(&joined) {
        patterns.push(joined);
    }
    let full = compact(&app.name);
    if full.len() >= 5 && !patterns.contains(&full) {
        patterns.push(full);
    }
    patterns
}

fn publisher_patterns(app: &AppEntry) -> Vec<String> {
    let mut patterns = publisher_tokens(app);
    let full = compact(app.publisher.as_deref().unwrap_or(""));
    if full.len() >= 5 && !patterns.contains(&full) {
        patterns.push(full);
    }
    for alias in leftover_rules::publisher_aliases(app.publisher.as_deref().unwrap_or("")) {
        if !patterns.contains(&alias) {
            patterns.push(alias);
        }
    }
    patterns
}

fn matches_pattern(candidate: &str, patterns: &[String]) -> bool {
    let candidate = compact(candidate);
    if candidate.len() < 3 {
        return false;
    }
    patterns.iter().any(|pattern| {
        if pattern.len() < 3 {
            return false;
        }
        candidate == *pattern
            || (pattern.len() >= 6 && candidate.contains(pattern))
            || (candidate.len() >= 6 && pattern.contains(&candidate))
    })
}

fn scan_install_location(scanner: &mut Scanner) {
    let Some(location) = scanner.app.install_location.as_deref() else {
        return;
    };
    let path = PathBuf::from(location);
    if !path.exists() {
        return;
    }
    let size = dir_size(&path);
    scanner.add(
        JunkKind::Dir,
        path.to_string_lossy().to_string(),
        scanner.app.name.clone(),
        Some(size),
        "install_location",
        Confidence::High,
        "Uygulamanın kayıtlı kurulum klasörü",
    );
}

fn scan_shortcuts(scanner: &mut Scanner) {
    let Some(location) = scanner.app.install_location.as_deref() else {
        return;
    };
    let roots = [
        crate::core::safety::roaming_app_data()
            .map(|p| p.join(r"Microsoft\Windows\Start Menu\Programs")),
        crate::core::safety::program_data()
            .map(|p| p.join(r"Microsoft\Windows\Start Menu\Programs")),
        dirs::desktop_dir(),
        crate::core::safety::env_path("PUBLIC").map(|p| p.join("Desktop")),
    ];
    for root in roots.into_iter().flatten() {
        if !root.exists() {
            continue;
        }
        for entry in walkdir::WalkDir::new(&root)
            .max_depth(4)
            .into_iter()
            .flatten()
        {
            let path = entry.path();
            if path.extension().map(|v| v.eq_ignore_ascii_case("lnk")) != Some(true) {
                continue;
            }
            if !shortcut_contains(path, location)
                && !name_tokens(scanner.app)
                    .iter()
                    .any(|token| path.to_string_lossy().to_ascii_lowercase().contains(token))
            {
                continue;
            }
            scanner.add(
                JunkKind::Shortcut,
                path.to_string_lossy().to_string(),
                path.file_name()
                    .map(|v| v.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.to_string_lossy().to_string()),
                None,
                "shortcut_target",
                // A filename match alone is weak evidence; a shortcut is never
                // pre-selected for quarantine.
                Confidence::Medium,
                "Kurulum klasörünü işaret eden kısayol",
            );
        }
    }
}

fn scan_registry(scanner: &mut Scanner, deep: bool) {
    let product_tokens = name_patterns(scanner.app);
    let publisher_tokens = publisher_patterns(scanner.app);
    if product_tokens.is_empty() && publisher_tokens.is_empty() {
        return;
    }

    let roots: [(winreg::HKEY, &str, u32); 3] = [
        (
            winreg::enums::HKEY_CURRENT_USER,
            "HKCU\\Software",
            winreg::enums::KEY_READ,
        ),
        (
            winreg::enums::HKEY_LOCAL_MACHINE,
            "HKLM\\SOFTWARE",
            winreg::enums::KEY_READ | winreg::enums::KEY_WOW64_64KEY,
        ),
        (
            winreg::enums::HKEY_LOCAL_MACHINE,
            "HKLM\\SOFTWARE\\WOW6432Node",
            winreg::enums::KEY_READ | winreg::enums::KEY_WOW64_64KEY,
        ),
    ];

    for (hive, label, flags) in roots {
        let sub = label
            .split_once("\\")
            .map(|(_, rest)| rest)
            .unwrap_or_default();
        let Ok(root) = winreg::RegKey::predef(hive).open_subkey_with_flags(sub, flags) else {
            continue;
        };
        for key in root.enum_keys().flatten() {
            let product_match = matches_pattern(&key, &product_tokens);
            let publisher_match = matches_pattern(&key, &publisher_tokens);
            if !product_match && !publisher_match {
                continue;
            }
            // Publisher-only matches are shared by other products; only keep
            // them when this publisher has a single installed application.
            if publisher_match && !product_match && publisher_shared(scanner, &publisher_tokens) {
                continue;
            }
            let path = format!("{label}\\{key}");
            scanner.add(
                JunkKind::RegKey,
                path.clone(),
                format!("{label}\\{key}"),
                None,
                if product_match {
                    "registry_product"
                } else {
                    "registry_publisher"
                },
                Confidence::Medium,
                "Ürün veya yayıncı adıyla eşleşen yazılım kayıt anahtarı",
            );
            if deep && (product_match || publisher_match) {
                scan_registry_children(
                    scanner,
                    &root,
                    &key,
                    label,
                    &product_tokens,
                    &publisher_tokens,
                );
            }
        }

        // Curated vendor roots: some products keep their configuration under a
        // vendor key that does not match the product name. Only children whose
        // own name matches the product are considered, and publisher-shared
        // keys are still left alone.
        if deep {
            for vendor in leftover_rules::for_app(scanner.app).vendors {
                if matches_pattern(&vendor, &product_tokens) {
                    continue;
                }
                let Ok(vendor_key) = root.open_subkey(&vendor) else {
                    continue;
                };
                if publisher_shared(scanner, &publisher_tokens) {
                    continue;
                }
                for child in vendor_key.enum_keys().flatten() {
                    if !matches_pattern(&child, &product_tokens) {
                        continue;
                    }
                    let path = format!("{label}\\{vendor}\\{child}");
                    scanner.add(
                        JunkKind::RegKey,
                        path.clone(),
                        path,
                        None,
                        "known_vendor_product",
                        Confidence::Medium,
                        "Bilinen yayıncı kayıt kökü altındaki ürün alt anahtarı",
                    );
                }
            }
        }
    }
}

/// True when another installed application shares the publisher. A publisher
/// key is not safe to delete in that case, and neither are its children.
fn publisher_shared(scanner: &Scanner, publisher_tokens: &[String]) -> bool {
    scanner
        .all_apps
        .iter()
        .filter(|app| app.id != scanner.app.id)
        .any(|app| {
            app.publisher
                .as_deref()
                .map(|publisher| {
                    let lower = publisher.to_ascii_lowercase();
                    publisher_tokens.iter().any(|token| lower.contains(token))
                })
                .unwrap_or(false)
        })
}

/// Deep mode: `Software\Vendor\Product`. Only children whose own name matches
/// the product are added, so an unrelated configuration key under a matched
/// vendor folder stays untouched.
fn scan_registry_children(
    scanner: &mut Scanner,
    root: &winreg::RegKey,
    vendor: &str,
    label: &str,
    product_tokens: &[String],
    publisher_tokens: &[String],
) {
    let vendor_is_product = matches_pattern(vendor, product_tokens);
    if !vendor_is_product && publisher_shared(scanner, publisher_tokens) {
        return;
    }
    let Ok(vendor_key) = root.open_subkey(vendor) else {
        return;
    };
    for child in vendor_key.enum_keys().flatten() {
        if !matches_pattern(&child, product_tokens) {
            continue;
        }
        let path = format!("{label}\\{vendor}\\{child}");
        scanner.add(
            JunkKind::RegKey,
            path.clone(),
            path,
            None,
            "registry_deep_product",
            Confidence::Medium,
            "Yayıncının yazılım kayıt klasörü altındaki ürün alt anahtarı",
        );
    }
}

fn scan_startup(scanner: &mut Scanner) {
    let location = scanner
        .app
        .install_location
        .as_deref()
        .map(|value| value.to_ascii_lowercase());
    let patterns = name_patterns(scanner.app);
    if patterns.is_empty() && location.is_none() {
        return;
    }

    let roots: [(winreg::HKEY, &str, &str, u32); 3] = [
        (
            winreg::enums::HKEY_CURRENT_USER,
            "HKCU",
            r"Software\Microsoft\Windows\CurrentVersion",
            winreg::enums::KEY_READ,
        ),
        (
            winreg::enums::HKEY_LOCAL_MACHINE,
            "HKLM",
            r"Software\Microsoft\Windows\CurrentVersion",
            winreg::enums::KEY_READ | winreg::enums::KEY_WOW64_64KEY,
        ),
        (
            winreg::enums::HKEY_LOCAL_MACHINE,
            "HKLM",
            r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion",
            winreg::enums::KEY_READ | winreg::enums::KEY_WOW64_64KEY,
        ),
    ];

    for (hive, label, base, flags) in roots {
        for sub in ["Run", "RunOnce"] {
            let path = format!("{base}\\{sub}");
            let Ok(key) = winreg::RegKey::predef(hive).open_subkey_with_flags(&path, flags) else {
                continue;
            };
            for (name, _) in key.enum_values().flatten() {
                let Ok(command) = key.get_value::<String, _>(&name) else {
                    continue;
                };
                let location_match = location
                    .as_deref()
                    .map(|location| command.to_ascii_lowercase().contains(location))
                    .unwrap_or(false);
                if !location_match && !matches_pattern(&name, &patterns) {
                    continue;
                }
                scanner.add(
                    JunkKind::RegValue,
                    format!("{label}\\{path}\\{name}"),
                    name.clone(),
                    None,
                    "startup_value",
                    Confidence::Medium,
                    "Bu uygulamayı işaret eden başlangıç girdisi",
                );
            }
        }
    }
}

fn scan_services(scanner: &mut Scanner) {
    let Some(location) = scanner.app.install_location.as_deref() else {
        return;
    };
    let script = r#"@(Get-CimInstance Win32_Service | Select-Object Name,DisplayName,PathName,StartMode) | ConvertTo-Json -Compress"#;
    let Ok(services) = crate::core::util::powershell_json::<Vec<RawService>>(script) else {
        return;
    };
    for service in services {
        let Some(path_name) = service.path_name.as_deref() else {
            continue;
        };
        if !path_name
            .to_ascii_lowercase()
            .contains(&location.to_ascii_lowercase())
        {
            continue;
        }
        scanner.add(
            JunkKind::Service,
            service.name.clone(),
            service.display_name.unwrap_or(service.name),
            None,
            "service_path",
            Confidence::High,
            "Çalıştırılabilir dosyası kurulum klasöründe olan Windows servisi",
        );
        let _ = service.start_mode;
    }
}

fn scan_tasks(scanner: &mut Scanner) {
    let Some(location) = scanner.app.install_location.as_deref() else {
        return;
    };
    let script = r#"@(Get-ScheduledTask | ForEach-Object { [pscustomobject]@{ TaskName=$_.TaskName; TaskPath=$_.TaskPath; Actions=($_.Actions | ForEach-Object { "$($_.Execute) $($_.Arguments)" }) -join ' | ' } }) | ConvertTo-Json -Compress"#;
    let Ok(tasks) = crate::core::util::powershell_json::<Vec<RawTask>>(script) else {
        return;
    };
    for task in tasks {
        let Some(actions) = task.actions.as_deref() else {
            continue;
        };
        if !actions
            .to_ascii_lowercase()
            .contains(&location.to_ascii_lowercase())
        {
            continue;
        }
        let path = format!("{}{}", task.task_path.unwrap_or_default(), task.task_name);
        scanner.add(
            JunkKind::Task,
            path.clone(),
            path,
            None,
            "scheduled_task",
            Confidence::High,
            "Kurulum klasöründen program çalıştıran zamanlanmış görev",
        );
    }
}

fn scan_known_folders(scanner: &mut Scanner) {
    let rule = leftover_rules::for_app(scanner.app);
    if rule.folders.is_empty() {
        return;
    }
    let roots = [
        crate::core::safety::program_files(),
        crate::core::safety::program_files_x86(),
        crate::core::safety::program_data(),
        crate::core::safety::local_app_data(),
        crate::core::safety::roaming_app_data(),
    ];
    for root in roots.into_iter().flatten() {
        for hint in &rule.folders {
            let relative = hint.replace('/', "\\");
            let path = root.join(&relative);
            if !path.exists() {
                continue;
            }
            let size = dir_size(&path);
            scanner.add(
                JunkKind::Dir,
                path.to_string_lossy().to_string(),
                relative.clone(),
                Some(size),
                "known_folder",
                Confidence::High,
                "Bu ürün için bilinen kurulum veya veri klasörü",
            );
        }
    }
}

fn scan_data_folders(scanner: &mut Scanner) {
    let mut candidates = Vec::new();
    if let Some(pd) = crate::core::safety::program_data() {
        candidates.push(pd);
    }
    if let Some(local) = crate::core::safety::local_app_data() {
        candidates.push(local.clone());
        if let Some(family) = scanner.app.package_family_name.as_deref() {
            let package_data = local.join("Packages").join(family);
            if package_data.exists() {
                candidates.push(package_data);
            }
        }
    }
    if let Some(roaming) = crate::core::safety::roaming_app_data() {
        candidates.push(roaming);
    }

    let names = name_patterns(scanner.app);
    let publisher = publisher_patterns(scanner.app);
    // A publisher-only match is only safe when no other installed product
    // shares that publisher; otherwise the folder may belong to a sibling.
    let publisher_blocked = publisher_shared(scanner, &publisher);
    if names.is_empty() && (publisher.is_empty() || publisher_blocked) {
        return;
    }

    for root in candidates {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            // `%LOCALAPPDATA%\Microsoft`, `%APPDATA%\Adobe` and friends are
            // shared by every product from that vendor, including Windows
            // itself. Offering them as one application's leftover is data loss.
            if is_shared_data_folder(&name) {
                continue;
            }
            let product_match = matches_pattern(&name, &names);
            let publisher_match = !publisher_blocked && matches_pattern(&name, &publisher);
            if !product_match && !publisher_match {
                continue;
            }
            let size = dir_size(&entry.path());
            scanner.add(
                JunkKind::Dir,
                entry.path().to_string_lossy().to_string(),
                name,
                Some(size),
                if product_match {
                    "data_folder"
                } else {
                    "data_folder_publisher"
                },
                Confidence::Medium,
                "Adı ürün veya yayıncıyla eşleşen veri klasörü",
            );
        }
    }
}

fn scan_appcompat(scanner: &mut Scanner) {
    let Some(location) = scanner.app.install_location.as_deref() else {
        return;
    };
    let path = r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers";
    let Ok(key) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey_with_flags(path, winreg::enums::KEY_READ)
    else {
        return;
    };
    for (name, _) in key.enum_values().flatten() {
        if !name
            .to_ascii_lowercase()
            .contains(&location.to_ascii_lowercase())
        {
            continue;
        }
        scanner.add(
            JunkKind::RegValue,
            format!("HKCU\\{path}\\{name}"),
            name.clone(),
            None,
            "appcompat",
            Confidence::Low,
            "Kurulum klasöründeki bir dosya için AppCompat uyumluluk bayrağı",
        );
    }
}

pub fn scan_leftovers(app: &AppEntry, all_apps: &[AppEntry], deep_registry: bool) -> Vec<JunkItem> {
    // Service and scheduled-task enumeration each start a PowerShell process
    // and take seconds. They are independent, so they run alongside the local
    // filesystem and registry checks instead of blocking them.
    let (fast_items, service_items, task_items) = std::thread::scope(|scope| {
        let services = scope.spawn(|| {
            let mut scanner = Scanner::new(app, all_apps);
            scan_services(&mut scanner);
            scanner.items
        });
        let tasks = scope.spawn(|| {
            let mut scanner = Scanner::new(app, all_apps);
            scan_tasks(&mut scanner);
            scanner.items
        });

        let mut scanner = Scanner::new(app, all_apps);
        scan_install_location(&mut scanner);
        scan_shortcuts(&mut scanner);
        scan_registry(&mut scanner, deep_registry);
        scan_startup(&mut scanner);
        scan_data_folders(&mut scanner);
        scan_known_folders(&mut scanner);
        scan_appcompat(&mut scanner);

        (
            scanner.items,
            services.join().unwrap_or_default(),
            tasks.join().unwrap_or_default(),
        )
    });

    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for item in fast_items
        .into_iter()
        .chain(service_items)
        .chain(task_items)
    {
        let key = format!("{:?}:{}", item.kind, item.path.to_ascii_lowercase());
        if seen.insert(key) {
            items.push(item);
        }
    }

    items.sort_by(|a, b| {
        let rank = |value: Confidence| match value {
            Confidence::High => 0,
            Confidence::Medium => 1,
            Confidence::Low => 2,
        };
        rank(a.confidence).cmp(&rank(b.confidence)).then_with(|| {
            a.display_name
                .to_ascii_lowercase()
                .cmp(&b.display_name.to_ascii_lowercase())
        })
    });
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, publisher: Option<&str>) -> AppEntry {
        AppEntry {
            id: format!("test:{name}"),
            name: name.to_string(),
            publisher: publisher.map(|v| v.to_string()),
            install_location: Some(r"C:\Program Files\Example".to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn name_tokens_drop_generic_words_and_short_fragments() {
        let tokens = name_tokens(&app("Example Pro Setup", None));
        assert!(tokens.contains(&"example".to_string()));
        // "pro" and "setup" are generic, "too" would be too short.
        assert!(!tokens.contains(&"pro".to_string()));
        assert!(!tokens.contains(&"setup".to_string()));
    }

    #[test]
    fn name_tokens_keep_multiword_products() {
        let tokens = name_tokens(&app("Visual Studio Code", None));
        assert!(tokens.contains(&"visual".to_string()));
        assert!(tokens.contains(&"studio".to_string()));
        assert!(tokens.contains(&"code".to_string()));
    }

    #[test]
    fn matches_pattern_requires_enough_signal() {
        let patterns = vec!["example".to_string()];
        // Exact match works.
        assert!(matches_pattern("Example", &patterns));
        // Too little signal: both sides under three characters after compaction.
        assert!(!matches_pattern("Ex", &patterns));
        // Empty pattern list never matches.
        assert!(!matches_pattern("Example", &[]));
    }

    #[test]
    fn short_known_aliases_match_exactly() {
        // "vlc" is a curated alias and is only three characters long.
        assert!(matches_pattern("VLC", &["vlc".to_string()]));
        assert!(!matches_pattern("VLC Media Player", &["vlc".to_string()]));
    }

    #[test]
    fn matches_pattern_detects_containment_on_both_sides() {
        let patterns = vec!["exampleeditor".to_string()];
        // Candidate contains the pattern.
        assert!(matches_pattern("Example Editor Pro", &patterns));
        // Pattern contains the candidate.
        assert!(matches_pattern("ExampleEditor", &["example".to_string()]));
    }

    #[test]
    fn publisher_patterns_include_full_publisher() {
        let patterns = publisher_patterns(&app("Anything", Some("Some Vendor Inc.")));
        assert!(patterns.iter().any(|p| p.contains("some vendor")));
    }

    #[test]
    fn publisher_tokens_strip_legal_suffixes_without_mangling_names() {
        let tokens = publisher_tokens(&app("Anything", Some("Incredible Inc.")));
        assert!(tokens.contains(&"incredible".to_string()));
        assert!(!tokens.contains(&"inc".to_string()));

        let tokens = publisher_tokens(&app("Anything", Some("Pinnacle Ltd.")));
        assert!(tokens.contains(&"pinnacle".to_string()));
    }

    #[test]
    fn shared_vendor_data_folders_are_recognized() {
        assert!(is_shared_data_folder("Microsoft"));
        assert!(is_shared_data_folder("Adobe"));
        assert!(is_shared_data_folder("Packages"));
        assert!(is_shared_data_folder("Google"));
        assert!(!is_shared_data_folder("SomeVendor"));
    }

    #[test]
    fn scanner_deduplicates_identical_paths() {
        let target = app("Example", None);
        let all = vec![target.clone()];
        let mut scanner = Scanner::new(&target, &all);
        let path = r"C:\Program Files\Example".to_string();
        for _ in 0..3 {
            scanner.add(
                JunkKind::Dir,
                path.clone(),
                "Example".into(),
                Some(10),
                "install_location",
                Confidence::High,
                "test",
            );
        }
        assert_eq!(scanner.items.len(), 1);
    }

    #[test]
    fn scanner_skips_empty_paths() {
        let target = app("Example", None);
        let all = vec![target.clone()];
        let mut scanner = Scanner::new(&target, &all);
        scanner.add(
            JunkKind::File,
            "   ".into(),
            "Example".into(),
            None,
            "test",
            Confidence::High,
            "test",
        );
        assert!(scanner.items.is_empty());
    }

    #[test]
    fn scanner_drops_protected_locations() {
        let target = app("Example", None);
        let all = vec![target.clone()];
        let mut scanner = Scanner::new(&target, &all);
        // A Windows folder must never be offered as leftover.
        scanner.add(
            JunkKind::Dir,
            r"C:\Windows\System32".into(),
            "System32".into(),
            None,
            "test",
            Confidence::High,
            "test",
        );
        assert!(scanner.items.is_empty());
    }

    #[test]
    fn scanner_marks_high_confidence_as_selected() {
        let target = app("Example", None);
        let all = vec![target.clone()];
        let mut scanner = Scanner::new(&target, &all);
        scanner.add(
            JunkKind::Dir,
            r"C:\Program Files\Example".into(),
            "Example".into(),
            None,
            "install_location",
            Confidence::High,
            "test",
        );
        assert!(scanner.items[0].selected);
    }
}
