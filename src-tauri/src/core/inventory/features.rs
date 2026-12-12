use crate::core::models::{FeatureEntry, UpdateEntry};
use crate::core::util::powershell_json;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawFeature {
    feature_name: String,
    state: serde_json::Value,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    description: Option<String>,
}

fn parse_feature_state(value: &serde_json::Value) -> (String, bool) {
    match value {
        serde_json::Value::String(s) => (s.clone(), s.eq_ignore_ascii_case("Enabled")),
        serde_json::Value::Number(n) => match n.as_u64() {
            Some(2) => ("Enabled".to_string(), true),
            Some(0) => ("Disabled".to_string(), false),
            Some(1) => ("DisablePending".to_string(), false),
            Some(3) => ("EnablePending".to_string(), false),
            Some(6) => ("DisabledWithPayloadRemoved".to_string(), false),
            Some(other) => (other.to_string(), false),
            None => ("Unknown".to_string(), false),
        },
        _ => ("Unknown".to_string(), false),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawUpdate {
    hot_fix_i_d: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    installed_on: Option<String>,
}

pub fn list_features() -> anyhow::Result<Vec<FeatureEntry>> {
    let script = r#"@(Get-WindowsOptionalFeature -Online | Select-Object FeatureName,State,DisplayName,Description) | ConvertTo-Json -Compress"#;
    let raw: Vec<RawFeature> = powershell_json(script)?;
    let mut result: Vec<FeatureEntry> = raw
        .into_iter()
        .map(|item| {
            let (state, enabled) = parse_feature_state(&item.state);
            FeatureEntry {
                name: item.feature_name.clone(),
                display_name: item
                    .display_name
                    .filter(|v| !v.trim().is_empty())
                    .unwrap_or(item.feature_name),
                description: item.description.filter(|v| !v.trim().is_empty()),
                state,
                enabled,
            }
        })
        .collect();
    result.sort_by(|a, b| {
        b.enabled.cmp(&a.enabled).then_with(|| {
            a.display_name
                .to_ascii_lowercase()
                .cmp(&b.display_name.to_ascii_lowercase())
        })
    });
    Ok(result)
}

pub fn set_feature(name: &str, enable: bool) -> anyhow::Result<String> {
    let action = if enable {
        "Enable-WindowsOptionalFeature"
    } else {
        "Disable-WindowsOptionalFeature"
    };
    let script = format!(
        "$r = {action} -Online -FeatureName {} -NoRestart -ErrorAction Stop; $r.RestartNeeded",
        ps_quote(name)
    );
    let (code, output) = crate::core::util::powershell_code(&script)?;
    if code != 0 {
        anyhow::bail!("{}", output.trim());
    }
    Ok(output.trim().to_string())
}

fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kb_is_extracted_from_a_servicing_package_name() {
        assert_eq!(
            kb_from_package_name("Package_for_RollupFix~31bf3856ad364e35~amd64~~19041.1.1.1")
                .as_deref(),
            None
        );
        assert_eq!(
            kb_from_package_name(
                "Microsoft-Windows-Client-Refresh-LanguagePack-Package~31bf3856ad364e35~amd64~tr-TR~10.0.19041.1"
            )
            .as_deref(),
            None
        );
        assert_eq!(
            kb_from_package_name("Package_for_KB5000001~31bf3856ad364e35~amd64~~10.0.1.2")
                .as_deref(),
            Some("KB5000001")
        );
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawPackage {
    package_name: String,
    #[serde(default)]
    install_time: Option<String>,
}

fn kb_from_package_name(name: &str) -> Option<String> {
    let upper = name.to_ascii_uppercase();
    let start = upper.find("KB")?;
    let digits: String = upper[start + 2..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    (!digits.is_empty()).then(|| format!("KB{digits}"))
}

pub fn list_updates() -> anyhow::Result<Vec<UpdateEntry>> {
    let script = r#"@(Get-HotFix | Select-Object HotFixID,Description,@{Name='InstalledOn';Expression={ if ($_.InstalledOn) { $_.InstalledOn.ToString('yyyy-MM-dd') } else { $null } }}) | ConvertTo-Json -Compress"#;
    let raw: Vec<RawUpdate> = powershell_json(script)?;
    let mut result: Vec<UpdateEntry> = raw
        .into_iter()
        .map(|item| UpdateEntry {
            kb: item.hot_fix_i_d.clone(),
            description: item.description,
            installed_on: item.installed_on,
            removable: item.hot_fix_i_d.to_ascii_uppercase().starts_with("KB"),
        })
        .collect();

    // `Get-HotFix` only lists QFE-style updates. Servicing-stack packages
    // (including many recent cumulative updates) appear only here, and those
    // are exactly the ones `Remove-WindowsPackage` can uninstall.
    let package_script = r#"@(Get-WindowsPackage -Online | Where-Object { $_.PackageState -eq 'Installed' } | Select-Object PackageName,@{Name='InstallTime';Expression={ if ($_.InstallTime) { $_.InstallTime.ToString('yyyy-MM-dd') } else { $null } }}) | ConvertTo-Json -Compress"#;
    if let Ok(packages) = crate::core::util::powershell_json::<Vec<RawPackage>>(package_script) {
        let mut seen: std::collections::HashSet<String> = result
            .iter()
            .map(|entry| entry.kb.to_ascii_uppercase())
            .collect();
        for package in packages {
            let Some(kb) = kb_from_package_name(&package.package_name) else {
                continue;
            };
            if !seen.insert(kb.clone()) {
                continue;
            }
            result.push(UpdateEntry {
                kb,
                description: Some(package.package_name),
                installed_on: package.install_time,
                removable: true,
            });
        }
    }

    result.sort_by(|a, b| b.kb.cmp(&a.kb));
    Ok(result)
}
