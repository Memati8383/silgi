import { locale } from "./i18n";
import type { AppSource, Confidence, InstallerKind, JunkKind, UninstallMethod } from "./api";

export function formatBytes(value?: number | null): string {
  if (value === undefined || value === null) return "—";
  if (value <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const index = Math.min(Math.floor(Math.log(value) / Math.log(1024)), units.length - 1);
  const size = value / 1024 ** index;
  const digits = size >= 100 || index === 0 ? 0 : size >= 10 ? 1 : 2;
  return `${size.toFixed(digits)} ${units[index]}`;
}

export function formatDate(value?: string | null): string {
  if (!value) return "—";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return new Intl.DateTimeFormat(locale.value === "tr" ? "tr-TR" : "en-US", {
    year: "numeric",
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  }).format(date);
}

export function formatDateShort(value?: string | null): string {
  if (!value) return "—";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return new Intl.DateTimeFormat(locale.value === "tr" ? "tr-TR" : "en-US", {
    year: "numeric",
    month: "short",
    day: "numeric",
  }).format(date);
}

const sourceTr: Record<string, string> = {
  unknown: "Bilinmiyor",
  registry64: "Masaüstü (64-bit)",
  registry32: "Masaüstü (32-bit)",
  registry_user: "Bu kullanıcı",
  msi: "Windows Installer",
  store: "Microsoft Store",
  steam: "Steam",
  epic: "Epic Games",
  ea: "EA App",
  gog: "GOG",
  battle_net: "Battle.net",
  riot: "Riot",
  scoop: "Scoop",
  chocolatey: "Chocolatey",
  winget: "WinGet",
  portable: "Taşınabilir",
  windows_feature: "Windows özelliği",
  windows_update: "Windows güncellemesi",
};

const sourceEn: Record<string, string> = {
  unknown: "Unknown",
  registry64: "Desktop (64-bit)",
  registry32: "Desktop (32-bit)",
  registry_user: "This user",
  msi: "Windows Installer",
  store: "Microsoft Store",
  steam: "Steam",
  epic: "Epic Games",
  ea: "EA App",
  gog: "GOG",
  battle_net: "Battle.net",
  riot: "Riot",
  scoop: "Scoop",
  chocolatey: "Chocolatey",
  winget: "WinGet",
  portable: "Portable",
  windows_feature: "Windows feature",
  windows_update: "Windows update",
};

export function sourceLabel(source: AppSource): string {
  const table = locale.value === "tr" ? sourceTr : sourceEn;
  return table[source] ?? source;
}

const methodTr: Record<UninstallMethod, string> = {
  none: "Kayıtlı kaldırıcı yok",
  msi: "Windows Installer (MSI)",
  command: "Uygulama kaldırıcısı",
  store: "Microsoft Store",
  steam: "Steam",
  scoop: "Scoop",
  chocolatey: "Chocolatey",
  winget: "WinGet",
  windows_feature: "Windows özelliği",
  windows_update: "Windows güncellemesi",
};

const methodEn: Record<UninstallMethod, string> = {
  none: "No registered uninstaller",
  msi: "Windows Installer (MSI)",
  command: "Application uninstaller",
  store: "Microsoft Store",
  steam: "Steam",
  scoop: "Scoop",
  chocolatey: "Chocolatey",
  winget: "WinGet",
  windows_feature: "Windows feature",
  windows_update: "Windows update",
};

export function methodLabel(method: UninstallMethod): string {
  return (locale.value === "tr" ? methodTr : methodEn)[method] ?? method;
}

export function installerLabel(installer: InstallerKind): string {
  const table: Record<string, string> = {
    unknown: "Unknown",
    msi: "MSI",
    inno: "Inno Setup",
    nsis: "NSIS",
    install_shield: "InstallShield",
    burn: "WiX Burn",
    squirrel: "Squirrel",
    msix: "MSIX",
    steam: "Steam",
    scoop: "Scoop",
    chocolatey: "Chocolatey",
    winget: "WinGet",
    windows_feature: "Windows feature",
    windows_update: "Windows update",
  };
  return table[installer] ?? installer;
}

export function confidenceLabel(confidence: Confidence): string {
  const table = {
    high: locale.value === "tr" ? "Yüksek" : "High",
    medium: locale.value === "tr" ? "Orta" : "Medium",
    low: locale.value === "tr" ? "Düşük" : "Low",
  };
  return table[confidence];
}

const kindTr: Record<string, string> = {
  file: "Dosya",
  dir: "Klasör",
  shortcut: "Kısayol",
  reg_key: "Kayıt anahtarı",
  reg_value: "Kayıt değeri",
  service: "Hizmet",
  task: "Görev",
  prefetch: "Prefetch",
  firewall_rule: "Güvenlik duvarı",
};

const kindEn: Record<string, string> = {
  file: "File",
  dir: "Folder",
  shortcut: "Shortcut",
  reg_key: "Registry key",
  reg_value: "Registry value",
  service: "Service",
  task: "Task",
  prefetch: "Prefetch",
  firewall_rule: "Firewall rule",
};

export function kindLabel(kind: JunkKind): string {
  return (locale.value === "tr" ? kindTr : kindEn)[kind] ?? kind;
}

const reasonTr: Record<string, string> = {
  install_location: "Uygulamanın kayıtlı kurulum klasörü",
  shortcut_target: "Kurulum klasörünü işaret eden kısayol",
  registry_product: "Ürün adıyla eşleşen kayıt anahtarı",
  registry_publisher: "Yayıncı adıyla eşleşen kayıt anahtarı",
  startup_value: "Uygulamayı başlatan başlangıç girdisi",
  service_path: "Çalıştırılabilir dosyası kurulum klasöründe olan hizmet",
  scheduled_task: "Kurulum klasöründen program çalıştıran görev",
  prefetch: "Windows Prefetch kaydı",
  data_folder: "Adı uygulamayla eşleşen veri klasörü",
  uninstall_key: "Kaldırıcının silmediği kayıt girdisi",
};

const reasonEn: Record<string, string> = {
  install_location: "The application's registered install folder",
  shortcut_target: "A shortcut that points into the install folder",
  registry_product: "A registry key that matches the product name",
  registry_publisher: "A registry key that matches the publisher",
  startup_value: "A startup entry that launches this application",
  service_path: "A service whose binary lives in the install folder",
  scheduled_task: "A task that runs a program from the install folder",
  prefetch: "A Windows Prefetch record",
  data_folder: "A data folder whose name matches the application",
  uninstall_key: "The uninstall entry the uninstaller did not remove",
};

export function evidenceReason(evidence: string): string {
  const table = locale.value === "tr" ? reasonTr : reasonEn;
  return table[evidence] ?? evidence;
}

export function uninstallStatusMessage(status: string): string {
  const table: Record<string, string> = {
    success: locale.value === "tr" ? "Uygulama kaldırıldı." : "Application removed.",
    partial:
      locale.value === "tr"
        ? "Kaldırma tamamlanmadı. Ayrıntıları inceleyin."
        : "The removal did not complete. Check the details.",
    failed: locale.value === "tr" ? "Kaldırma başarısız oldu." : "The removal failed.",
    no_uninstaller:
      locale.value === "tr" ? "Kayıtlı bir kaldırıcı yok." : "No uninstaller is registered.",
  };
  return table[status] ?? status;
}

export function statusLabel(status: string): string {
  const table: Record<string, string> = {
    success: locale.value === "tr" ? "Başarılı" : "Success",
    partial: locale.value === "tr" ? "Kısmi" : "Partial",
    failed: locale.value === "tr" ? "Başarısız" : "Failed",
    no_uninstaller: locale.value === "tr" ? "Kaldırıcı yok" : "No uninstaller",
  };
  return table[status] ?? status;
}

export function statusTone(status: string): "success" | "warning" | "danger" | "" {
  if (status === "success") return "success";
  if (status === "partial" || status === "no_uninstaller") return "warning";
  if (status === "failed") return "danger";
  return "";
}

export function appInitial(name: string): string {
  return name.trim().charAt(0).toUpperCase() || "?";
}
