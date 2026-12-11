use crate::core::models::{AppEntry, AppSource, InstallerKind};
use crate::core::util::powershell_json;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawPackage {
    name: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    publisher_display_name: Option<String>,
    #[serde(default)]
    package_full_name: Option<String>,
    #[serde(default)]
    package_family_name: Option<String>,
    #[serde(default)]
    install_location: Option<String>,
    #[serde(default)]
    is_framework: bool,
    #[serde(default)]
    is_resource_package: bool,
    #[serde(default)]
    signature_kind: Option<String>,
}

fn is_guid_name(name: &str) -> bool {
    name.len() >= 36
        && name.chars().nth(8) == Some('-')
        && name.chars().nth(13) == Some('-')
        && name.chars().nth(18) == Some('-')
}

fn is_protected_package(name: &str, publisher: &str, signature: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let publisher = publisher.to_ascii_lowercase();
    signature.eq_ignore_ascii_case("System")
        || is_guid_name(&name)
        || name.starts_with("microsoft.")
        || name.starts_with("windows.")
        || name.starts_with("microsoftwindows.")
        || name.starts_with("microsoftcorporation.")
        || publisher.contains("microsoft")
}

pub fn read_store_apps() -> Vec<AppEntry> {
    let script = r#"$start = @{}; try { Get-StartApps | ForEach-Object { $p = $_.AppID.Split('!')[0]; if ($p -and -not $start.ContainsKey($p)) { $start[$p] = $_.Name } } } catch {}; $items = @(Get-AppxPackage | ForEach-Object { $friendly = $null; if ($_.PackageFamilyName -and $start.ContainsKey($_.PackageFamilyName)) { $friendly = $start[$_.PackageFamilyName] }; [pscustomobject]@{ Name = $_.Name; DisplayName = $friendly; Version = if ($_.Version) { $_.Version.ToString() } else { $null }; PublisherDisplayName = $_.PublisherDisplayName; PackageFullName = $_.PackageFullName; PackageFamilyName = $_.PackageFamilyName; InstallLocation = $_.InstallLocation; IsFramework = $_.IsFramework; IsResourcePackage = $_.IsResourcePackage; SignatureKind = [string]$_.SignatureKind } }); if ($items.Count -eq 0) { '[]' } else { ConvertTo-Json -InputObject $items -Compress -Depth 3 }"#;
    let Ok(packages) = powershell_json::<Vec<RawPackage>>(script) else {
        return Vec::new();
    };

    let mut result = Vec::new();
    for package in packages {
        if package.is_framework || package.is_resource_package {
            continue;
        }
        if package.name.trim().is_empty() {
            continue;
        }
        let family = package.package_family_name.unwrap_or_default();
        let publisher = package
            .publisher_display_name
            .filter(|value| !value.trim().is_empty());
        let signature = package.signature_kind.unwrap_or_default();
        let protected = is_protected_package(
            &package.name,
            publisher.as_deref().unwrap_or(""),
            &signature,
        );
        let display_name = package
            .display_name
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| package.name.clone());

        let id_key = if family.is_empty() {
            package
                .package_full_name
                .clone()
                .unwrap_or_else(|| package.name.clone())
        } else {
            family.clone()
        };

        result.push(AppEntry {
            id: AppEntry::stable_id("store", &id_key),
            name: display_name,
            version: package.version,
            publisher,
            install_location: package
                .install_location
                .filter(|value| !value.trim().is_empty()),
            install_source: None,
            uninstall_string: None,
            quiet_uninstall_string: None,
            display_icon: None,
            icon: None,
            source: AppSource::Store,
            installer: InstallerKind::Msix,
            size_bytes: None,
            install_date: None,
            product_code: None,
            package_full_name: package
                .package_full_name
                .filter(|value| !value.trim().is_empty()),
            package_family_name: (!family.is_empty()).then_some(family),
            registry_path: None,
            is_64_bit: true,
            is_hidden: protected,
            is_protected: protected,
            is_orphaned: false,
            is_system_component: protected,
            is_update: false,
            parent_key_name: None,
            url: None,
            startup_count: 0,
            tags: vec!["store".into(), "msix".into()],
        });
    }
    result.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    result
}
