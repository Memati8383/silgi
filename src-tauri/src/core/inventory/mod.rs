pub mod extensions;
pub mod features;
pub mod packages;
pub mod portable;
pub mod registry;
pub mod steam;
pub mod store;

use crate::core::models::{AppEntry, Settings};
use crate::core::safety;

pub fn list_apps(settings: &Settings) -> Vec<AppEntry> {
    let mut apps = registry::read_registry_apps();

    if settings.include_store {
        apps.extend(store::read_store_apps());
    }
    apps.extend(steam::read_steam_apps());
    apps.extend(packages::read_scoop_apps());
    apps.extend(packages::read_chocolatey_apps());

    if settings.include_portable {
        let known: Vec<String> = apps
            .iter()
            .filter_map(|app| app.install_location.clone())
            .collect();
        let installed_names: std::collections::HashSet<String> = apps
            .iter()
            .map(|app| app.name.trim().to_ascii_lowercase())
            .collect();
        let known_names: std::collections::HashSet<String> = apps
            .iter()
            .filter_map(|app| {
                app.install_location
                    .as_deref()
                    .and_then(|location| std::path::Path::new(location).file_name())
                    .map(|name| name.to_string_lossy().to_ascii_lowercase())
            })
            .collect();
        let portable = portable::read_portable_apps(&known)
            .into_iter()
            .filter(|app| {
                let name = app.name.trim().to_ascii_lowercase();
                !name.is_empty()
                    && !installed_names.contains(&name)
                    && !known_names.contains(&name)
            })
            .collect::<Vec<_>>();
        apps.extend(portable);
    }

    // Remove obvious duplicates produced by overlapping sources (for example a
    // Chocolatey package that also writes an Uninstall registry key).
    apps.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.version.cmp(&b.version))
            .then_with(|| a.publisher.cmp(&b.publisher))
    });
    apps.dedup_by(|a, b| {
        a.id == b.id
            || (a.name.eq_ignore_ascii_case(&b.name)
                && a.version == b.version
                && a.publisher == b.publisher
                && a.install_location.is_some()
                && a.install_location == b.install_location)
    });

    for app in &mut apps {
        if let Some(location) = app.install_location.as_deref() {
            if safety::is_protected_path(std::path::Path::new(location)) {
                app.is_protected = true;
            }
        }
    }

    crate::core::icons::attach_icons(&mut apps);
    apps.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.publisher.cmp(&b.publisher))
    });
    apps
}
