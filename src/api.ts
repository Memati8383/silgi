import { invoke } from "@tauri-apps/api/core";

export type AppSource =
  | "unknown"
  | "registry64"
  | "registry32"
  | "registry_user"
  | "msi"
  | "store"
  | "steam"
  | "epic"
  | "ea"
  | "gog"
  | "battle_net"
  | "riot"
  | "scoop"
  | "chocolatey"
  | "winget"
  | "portable"
  | "windows_feature"
  | "windows_update";

export type InstallerKind =
  | "unknown"
  | "msi"
  | "inno"
  | "nsis"
  | "install_shield"
  | "burn"
  | "squirrel"
  | "msix"
  | "steam"
  | "scoop"
  | "chocolatey"
  | "winget"
  | "windows_feature"
  | "windows_update";

export interface AppEntry {
  id: string;
  name: string;
  version?: string | null;
  publisher?: string | null;
  installLocation?: string | null;
  installSource?: string | null;
  uninstallString?: string | null;
  quietUninstallString?: string | null;
  displayIcon?: string | null;
  icon?: string | null;
  source: AppSource;
  installer: InstallerKind;
  sizeBytes?: number | null;
  installDate?: string | null;
  productCode?: string | null;
  packageFullName?: string | null;
  packageFamilyName?: string | null;
  registryPath?: string | null;
  is64Bit: boolean;
  isHidden: boolean;
  isProtected: boolean;
  isOrphaned: boolean;
  isSystemComponent: boolean;
  isUpdate: boolean;
  parentKeyName?: string | null;
  url?: string | null;
  startupCount: number;
  tags: string[];
}

export type Confidence = "high" | "medium" | "low";
export type JunkKind =
  | "file"
  | "dir"
  | "shortcut"
  | "reg_key"
  | "reg_value"
  | "service"
  | "task"
  | "prefetch"
  | "firewall_rule";

export interface JunkItem {
  id: string;
  kind: JunkKind;
  path: string;
  displayName: string;
  sizeBytes?: number | null;
  evidence: string;
  confidence: Confidence;
  selected: boolean;
  protected: boolean;
  reason: string;
}

export type UninstallMethod =
  | "none"
  | "msi"
  | "command"
  | "store"
  | "steam"
  | "scoop"
  | "chocolatey"
  | "winget"
  | "windows_feature"
  | "windows_update";

export interface UninstallPlan {
  appId: string;
  appName: string;
  method: UninstallMethod;
  command?: string | null;
  requiresAdmin: boolean;
  quiet: boolean;
  warnings: string[];
  leftovers: JunkItem[];
}

export interface UninstallOptions {
  quiet: boolean;
  createRestorePoint: boolean;
  scanLeftovers: boolean;
  removeLeftovers: boolean;
  purgeLeftovers: boolean;
}

export interface ProgressEvent {
  appId: string;
  stage: string;
  message: string;
  percent: number;
  done: boolean;
  error?: string | null;
}

export interface UninstallResult {
  appId: string;
  status: string;
  exitCode?: number | null;
  message: string;
  log: string;
  leftovers: JunkItem[];
  removedEntry: boolean;
  rebootRequired: boolean;
  cancelled: boolean;
  quarantineSession?: string | null;
  quarantineCount: number;
  purgedCount: number;
  purgedBytes: number;
}

export interface PurgeResult {
  removed: number;
  failed: string[];
  sizeBytes: number;
}

export interface QuarantineItem {
  kind: JunkKind;
  originalPath: string;
  storedPath?: string | null;
  displayName: string;
  sizeBytes: number;
  evidence: string;
}

export interface QuarantineSession {
  id: string;
  appId: string;
  appName: string;
  createdAt: string;
  itemCount: number;
  sizeBytes: number;
  restored: boolean;
  items: QuarantineItem[];
  /** Items that could not be moved; the rest of the session is intact. */
  errors: string[];
}

export interface HistoryEntry {
  id: string;
  appId: string;
  appName: string;
  publisher?: string | null;
  createdAt: string;
  status: string;
  itemCount: number;
  sizeBytes: number;
  quarantineSession?: string | null;
  log?: string | null;
}

export type StartupKind = "registry" | "folder" | "service" | "task";

export interface StartupEntry {
  id: string;
  name: string;
  command: string;
  location: string;
  kind: StartupKind;
  enabled: boolean;
  canToggle: boolean;
  publisher?: string | null;
}

export interface FeatureEntry {
  name: string;
  displayName: string;
  description?: string | null;
  state: string;
  enabled: boolean;
}

export interface UpdateEntry {
  kb: string;
  description?: string | null;
  installedOn?: string | null;
  removable: boolean;
}

export interface ExtensionEntry {
  id: string;
  name: string;
  version?: string | null;
  description?: string | null;
  browser: string;
  profile: string;
  path: string;
  enabled: boolean;
}

export interface PackageEntry {
  id: string;
  name: string;
  version?: string | null;
  manager: string;
  installPath?: string | null;
  uninstallCommand?: string | null;
}

export interface Settings {
  language: string;
  theme: string;
  createRestorePoint: boolean;
  scanLeftovers: boolean;
  quietByDefault: boolean;
  includeStore: boolean;
  includePortable: boolean;
  includeHidden: boolean;
  quarantineDays: number;
  autoPruneQuarantine: boolean;
}

export interface AppInfo {
  name: string;
  version: string;
  dataDir: string;
  elevated: boolean;
  os: string;
  arch: string;
}

export interface BatchProgress {
  appId: string;
  appName: string;
  index: number;
  total: number;
  percent: number;
  done: boolean;
  error?: string | null;
}

export interface MonitorItem {
  id: string;
  kind: JunkKind;
  path: string;
  displayName: string;
  sizeBytes?: number | null;
}

export interface MonitorSession {
  id: string;
  createdAt: string;
  installer: string;
  exitCode?: number | null;
  items: MonitorItem[];
}

export interface RunningProcess {
  pid: number;
  name: string;
  path?: string | null;
}

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  checkForUpdate: () => invoke<string | null>("check_for_update"),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (next: Settings) => invoke<Settings>("save_settings", { next }),
  listApps: (force = false) => invoke<AppEntry[]>("list_apps", { force }),
  scanLeftovers: (appId: string) => invoke<JunkItem[]>("scan_leftovers", { appId }),
  planUninstall: (appId: string) => invoke<UninstallPlan>("plan_uninstall", { appId }),
  planBatch: (appIds: string[]) => invoke<UninstallPlan[]>("plan_batch", { appIds }),
  uninstallApp: (appId: string, options: UninstallOptions) =>
    invoke<UninstallResult>("uninstall_app", { appId, options }),
  uninstallBatch: (appIds: string[], options: UninstallOptions) =>
    invoke<UninstallResult[]>("uninstall_batch", { appIds, options }),
  quarantineLeftovers: (appId: string, items: JunkItem[]) =>
    invoke<QuarantineSession>("quarantine_leftovers", { appId, items }),
  purgeLeftovers: (appId: string, items: JunkItem[]) =>
    invoke<PurgeResult>("purge_leftovers", { appId, items }),
  forceClean: (appId: string, purge = false) =>
    invoke<QuarantineSession>("force_clean", { appId, purge }),
  listAppProcesses: (appId: string) => invoke<RunningProcess[]>("list_app_processes", { appId }),
  closeAppProcess: (pid: number) => invoke<void>("close_app_process", { pid }),
  listQuarantine: () => invoke<QuarantineSession[]>("list_quarantine"),
  restoreQuarantine: (id: string) => invoke<string[]>("restore_quarantine", { id }),
  deleteQuarantine: (id: string) => invoke<void>("delete_quarantine", { id }),
  pruneQuarantine: (days: number) => invoke<number>("prune_quarantine", { days }),
  listStartup: (force = false) => invoke<StartupEntry[]>("list_startup", { force }),
  setStartup: (id: string, enabled: boolean) => invoke<void>("set_startup", { id, enabled }),
  openStartupFolder: (path: string) => invoke<void>("open_startup_folder", { path }),
  listFeatures: (force = false) => invoke<FeatureEntry[]>("list_features", { force }),
  setFeature: (name: string, enabled: boolean) => invoke<string>("set_feature", { name, enabled }),
  listUpdates: (force = false) => invoke<UpdateEntry[]>("list_updates", { force }),
  uninstallUpdate: (kb: string) => invoke<string>("uninstall_update", { kb }),
  listExtensions: (force = false) => invoke<ExtensionEntry[]>("list_extensions", { force }),
  setExtension: (id: string, enabled: boolean) => invoke<void>("set_extension", { id, enabled }),
  removeExtension: (id: string) => invoke<void>("remove_extension", { id }),
  listPackages: (force = false) => invoke<PackageEntry[]>("list_packages", { force }),
  uninstallPackage: (manager: string, name: string) =>
    invoke<string>("uninstall_package", { manager, name }),
  listHistory: () => invoke<HistoryEntry[]>("list_history"),
  clearHistory: () => invoke<void>("clear_history"),
  monitorInstall: (installer: string) => invoke<MonitorSession>("monitor_install", { installer }),
  listMonitorSessions: () => invoke<MonitorSession[]>("list_monitor_sessions"),
  deleteMonitorSession: (id: string) => invoke<void>("delete_monitor_session", { id }),
  monitorLeftovers: (sessionId: string) => invoke<JunkItem[]>("monitor_leftovers", { sessionId }),
  exportReport: (format: "md" | "json") => invoke<string>("export_report", { format }),
  writeTextFile: (path: string, content: string) =>
    invoke<void>("write_text_file", { path, content }),
  relaunchElevated: () => invoke<boolean>("relaunch_elevated"),
  openInExplorer: (path: string) => invoke<void>("open_in_explorer", { path }),
  isElevated: () => invoke<boolean>("is_elevated"),
};

export function friendlyError(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error);
}
