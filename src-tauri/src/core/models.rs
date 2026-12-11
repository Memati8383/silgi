use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum AppSource {
    #[default]
    Unknown,
    Registry64,
    Registry32,
    RegistryUser,
    Msi,
    Store,
    Steam,
    Epic,
    Ea,
    Gog,
    BattleNet,
    Riot,
    Scoop,
    Chocolatey,
    Winget,
    Portable,
    WindowsFeature,
    WindowsUpdate,
}

impl AppSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Registry64 => "Desktop (64-bit)",
            Self::Registry32 => "Desktop (32-bit)",
            Self::RegistryUser => "This user",
            Self::Msi => "Windows Installer",
            Self::Store => "Microsoft Store",
            Self::Steam => "Steam",
            Self::Epic => "Epic Games",
            Self::Ea => "EA App",
            Self::Gog => "GOG",
            Self::BattleNet => "Battle.net",
            Self::Riot => "Riot",
            Self::Scoop => "Scoop",
            Self::Chocolatey => "Chocolatey",
            Self::Winget => "WinGet",
            Self::Portable => "Portable",
            Self::WindowsFeature => "Windows Feature",
            Self::WindowsUpdate => "Windows Update",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum InstallerKind {
    #[default]
    Unknown,
    Msi,
    Inno,
    Nsis,
    InstallShield,
    Burn,
    Squirrel,
    Msix,
    Steam,
    Scoop,
    Chocolatey,
    Winget,
    WindowsFeature,
    WindowsUpdate,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    High,
    Medium,
    #[default]
    Low,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum JunkKind {
    #[default]
    File,
    Dir,
    Shortcut,
    RegKey,
    RegValue,
    Service,
    Task,
    Prefetch,
    FirewallRule,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub publisher: Option<String>,
    pub install_location: Option<String>,
    pub install_source: Option<String>,
    pub uninstall_string: Option<String>,
    pub quiet_uninstall_string: Option<String>,
    pub display_icon: Option<String>,
    pub icon: Option<String>,
    pub source: AppSource,
    pub installer: InstallerKind,
    pub size_bytes: Option<u64>,
    pub install_date: Option<String>,
    pub product_code: Option<String>,
    pub package_full_name: Option<String>,
    pub package_family_name: Option<String>,
    pub registry_path: Option<String>,
    pub is_64_bit: bool,
    pub is_hidden: bool,
    pub is_protected: bool,
    pub is_orphaned: bool,
    pub is_system_component: bool,
    pub is_update: bool,
    pub parent_key_name: Option<String>,
    pub url: Option<String>,
    pub startup_count: usize,
    pub tags: Vec<String>,
}

impl AppEntry {
    pub fn stable_id(kind: &str, key: &str) -> String {
        format!("{kind}:{key}")
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum UninstallMethod {
    #[default]
    None,
    Msi,
    Command,
    Store,
    Steam,
    Scoop,
    Chocolatey,
    Winget,
    WindowsFeature,
    WindowsUpdate,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct JunkItem {
    pub id: String,
    pub kind: JunkKind,
    pub path: String,
    pub display_name: String,
    pub size_bytes: Option<u64>,
    pub evidence: String,
    pub confidence: Confidence,
    pub selected: bool,
    pub protected: bool,
    pub reason: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct UninstallPlan {
    pub app_id: String,
    pub app_name: String,
    pub method: UninstallMethod,
    pub command: Option<String>,
    pub requires_admin: bool,
    pub quiet: bool,
    pub warnings: Vec<String>,
    pub leftovers: Vec<JunkItem>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct UninstallResult {
    pub app_id: String,
    pub status: String,
    pub exit_code: Option<i32>,
    pub message: String,
    pub log: String,
    pub leftovers: Vec<JunkItem>,
    pub removed_entry: bool,
    pub reboot_required: bool,
    pub cancelled: bool,
    pub quarantine_session: Option<String>,
    pub quarantine_count: usize,
    pub purged_count: usize,
    pub purged_bytes: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct UninstallOptions {
    pub quiet: bool,
    pub create_restore_point: bool,
    pub scan_leftovers: bool,
    pub remove_leftovers: bool,
    /// Permanently delete approved leftovers instead of moving them to quarantine.
    /// This is irreversible and only applies when `remove_leftovers` is set.
    pub purge_leftovers: bool,
    /// Also look one level deeper (`Software\Vendor\Product`) when scanning
    /// for registry leftovers.
    #[serde(default)]
    pub deep_registry_scan: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct PurgeResult {
    pub removed: usize,
    pub failed: Vec<String>,
    pub size_bytes: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub app_id: String,
    pub stage: String,
    pub message: String,
    pub percent: f64,
    pub done: bool,
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct QuarantineItem {
    pub kind: JunkKind,
    pub original_path: String,
    pub stored_path: Option<String>,
    pub display_name: String,
    pub size_bytes: u64,
    pub evidence: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct QuarantineSession {
    pub id: String,
    pub app_id: String,
    pub app_name: String,
    pub created_at: String,
    pub item_count: usize,
    pub size_bytes: u64,
    pub restored: bool,
    pub items: Vec<QuarantineItem>,
    /// Items that could not be moved. Recorded instead of failing the whole
    /// session: the rest of the batch really was quarantined and must stay
    /// visible and restorable. `default` keeps old manifests readable.
    #[serde(default)]
    pub errors: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub app_id: String,
    pub app_name: String,
    pub publisher: Option<String>,
    pub created_at: String,
    pub status: String,
    pub item_count: usize,
    pub size_bytes: u64,
    pub quarantine_session: Option<String>,
    pub log: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum StartupKind {
    Registry,
    Folder,
    Service,
    #[default]
    Task,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct StartupEntry {
    pub id: String,
    pub name: String,
    pub command: String,
    pub location: String,
    pub kind: StartupKind,
    pub enabled: bool,
    pub can_toggle: bool,
    pub publisher: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct FeatureEntry {
    pub name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub state: String,
    pub enabled: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateEntry {
    pub kb: String,
    pub description: Option<String>,
    pub installed_on: Option<String>,
    pub removable: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionEntry {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub description: Option<String>,
    pub browser: String,
    pub profile: String,
    pub path: String,
    pub enabled: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct PackageEntry {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub manager: String,
    pub install_path: Option<String>,
    pub uninstall_command: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub language: String,
    pub theme: String,
    pub create_restore_point: bool,
    pub scan_leftovers: bool,
    pub quiet_by_default: bool,
    pub include_store: bool,
    pub include_portable: bool,
    pub include_hidden: bool,
    pub quarantine_days: u32,
    /// Delete quarantine sessions older than `quarantine_days` automatically
    /// on startup instead of waiting for a manual prune.
    #[serde(default)]
    pub auto_prune_quarantine: bool,
    /// Move approved leftovers to quarantine instead of permanently deleting
    /// them. Reversible and therefore the safe default.
    #[serde(default = "default_true")]
    pub quarantine_leftovers: bool,
    /// Show a confirmation dialog before any destructive action.
    #[serde(default = "default_true")]
    pub confirm_before_delete: bool,
    /// Also look one level deeper (`Software\Vendor\Product`) when scanning
    /// for registry leftovers. Off by default: the deeper keys are only
    /// matched by product name, but a wrong match deletes more than a leaf.
    #[serde(default)]
    pub deep_registry_scan: bool,
    /// Ask the uninstaller to close running target processes first.
    #[serde(default)]
    pub close_running_apps: bool,
    /// Include Windows components and hidden system packages in the list.
    #[serde(default)]
    pub show_system_apps: bool,
    /// Use the denser list layout.
    #[serde(default)]
    pub compact_list: bool,
    /// Refresh the current inventory view periodically while the app runs.
    #[serde(default)]
    pub auto_refresh: bool,
    /// Check GitHub Releases for a newer version at startup. Downloading still
    /// requires an explicit user action.
    #[serde(default = "default_true")]
    pub auto_update: bool,
    /// Watch the uninstall registry and common install roots for changes while
    /// Silgi is open.
    #[serde(default = "default_true")]
    pub real_time_monitor: bool,
}

fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "tr".into(),
            theme: "system".into(),
            create_restore_point: true,
            scan_leftovers: true,
            quiet_by_default: true,
            include_store: true,
            include_portable: true,
            include_hidden: false,
            quarantine_days: 30,
            // Quarantined files are real bytes on disk and were meant to be a
            // safety net, not a second copy of every uninstalled program.
            auto_prune_quarantine: true,
            quarantine_leftovers: true,
            confirm_before_delete: true,
            deep_registry_scan: false,
            close_running_apps: false,
            show_system_apps: false,
            compact_list: false,
            auto_refresh: false,
            auto_update: true,
            real_time_monitor: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub data_dir: String,
    pub elevated: bool,
    pub os: String,
    pub arch: String,
}
