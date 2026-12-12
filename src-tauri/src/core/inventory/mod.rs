pub mod extensions;
pub mod features;
pub mod packages;
pub mod portable;
pub mod registry;
pub mod steam;
pub mod store;
pub mod winget;

use crate::core::cache;
use crate::core::models::{AppEntry, Settings};
use crate::core::safety;

/// How long a freshly scanned inventory stays usable before the slow sources
/// are queried again. Manual refresh bypasses this entirely.
const INVENTORY_TTL_SECS: u64 = 600;

/// How much usable uninstall data an entry carries. When two sources report the
/// same product, the higher score is kept.
fn info_score(app: &AppEntry) -> u8 {
    let mut score = 0;
    if app.registry_path.is_some() {
        score += 8;
    }
    if app.uninstall_string.is_some() {
        score += 4;
    }
    if app.install_location.is_some() {
        score += 2;
    }
    if app.publisher.is_some() {
        score += 1;
    }
    if app.version.is_some() {
        score += 1;
    }
    score
}

/// Identity for duplicate detection: name, version and publisher, normalized.
fn product_key(app: &AppEntry) -> String {
    format!(
        "{}|{}|{}",
        app.name.trim().to_lowercase(),
        app.version
            .as_deref()
            .unwrap_or_default()
            .trim()
            .to_lowercase(),
        app.publisher
            .as_deref()
            .unwrap_or_default()
            .trim()
            .to_lowercase()
    )
}

/// Scan every enabled source without attaching icons. This is the expensive
/// part and the unit that gets cached.
fn scan_apps(settings: &Settings) -> Vec<AppEntry> {
    let mut apps = registry::read_registry_apps();

    // Portable scanning only needs the registry locations to avoid walking
    // folders that are already known applications. Everything else is
    // independent, so run the slow sources concurrently.
    let known: Vec<String> = apps
        .iter()
        .filter_map(|app| app.install_location.clone())
        .collect();
    let include_store = settings.include_store;
    let include_portable = settings.include_portable;

    let (store_apps, steam_apps, scoop_apps, choco_apps, portable_apps, winget_apps) =
        std::thread::scope(|scope| {
            let store = scope.spawn(|| {
                if include_store {
                    store::read_store_apps()
                } else {
                    Vec::new()
                }
            });
            let steam = scope.spawn(steam::read_steam_apps);
            let scoop = scope.spawn(packages::read_scoop_apps);
            let choco = scope.spawn(packages::read_chocolatey_apps);
            let winget = scope.spawn(winget::read_winget_apps);
            let portable = scope.spawn(|| {
                if include_portable {
                    portable::read_portable_apps(&known)
                } else {
                    Vec::new()
                }
            });

            (
                store.join().unwrap_or_default(),
                steam.join().unwrap_or_default(),
                scoop.join().unwrap_or_default(),
                choco.join().unwrap_or_default(),
                portable.join().unwrap_or_default(),
                winget.join().unwrap_or_default(),
            )
        });

    apps.extend(store_apps);
    apps.extend(steam_apps);
    apps.extend(scoop_apps);
    apps.extend(choco_apps);

    // `winget list` reports most of the registry inventory again. Only keep the
    // entries winget knows about that no other source already covers, so the
    // list does not double every installed program.
    if !winget_apps.is_empty() {
        let known_names: std::collections::HashSet<String> = apps
            .iter()
            .map(|app| app.name.trim().to_ascii_lowercase())
            .collect();
        apps.extend(
            winget_apps
                .into_iter()
                .filter(|app| !known_names.contains(&app.name.trim().to_ascii_lowercase())),
        );
    }

    if include_portable {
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
        let portable = portable_apps
            .into_iter()
            .filter(|app| {
                let name = app.name.trim().to_ascii_lowercase();
                !name.is_empty() && !installed_names.contains(&name) && !known_names.contains(&name)
            })
            .collect::<Vec<_>>();
        apps.extend(portable);
    }

    // Remove obvious duplicates produced by overlapping sources (for example a
    // Chocolatey package that also writes an Uninstall registry key).
    let mut seen_ids = std::collections::HashSet::new();
    apps.retain(|app| seen_ids.insert(app.id.clone()));
    // The richest entry wins when two sources describe the same product: a
    // registry row has an uninstall string and install path, while a package
    // manager row often has only a name and version.
    apps.sort_by_key(|app| std::cmp::Reverse(info_score(app)));
    let mut seen_products = std::collections::HashSet::new();
    apps.retain(|app| seen_products.insert(product_key(app)));
    apps.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.version.cmp(&b.version))
            .then_with(|| a.publisher.cmp(&b.publisher))
    });

    for app in &mut apps {
        if let Some(location) = app.install_location.as_deref()
            && safety::is_protected_path(std::path::Path::new(location))
        {
            app.is_protected = true;
        }
    }

    apps
}

/// Attach icons and apply the final display order. Icons are deliberately not
/// cached: the data URLs are large and extracting them is cheap compared to a
/// full inventory scan.
fn finalize(mut apps: Vec<AppEntry>) -> Vec<AppEntry> {
    crate::core::icons::attach_icons(&mut apps);
    apps.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.publisher.cmp(&b.publisher))
    });
    apps
}

pub fn list_apps(settings: &Settings) -> Vec<AppEntry> {
    finalize(scan_apps(settings))
}

pub fn list_apps_cached(settings: &Settings, force: bool) -> Vec<AppEntry> {
    let key = format!(
        "inventory-{}-{}",
        settings.include_store as u8, settings.include_portable as u8
    );
    let apps = cache::cached_filtered(
        &key,
        INVENTORY_TTL_SECS,
        force,
        || scan_apps(settings),
        |apps| !apps.is_empty(),
    );
    finalize(apps)
}

pub fn invalidate_cache() {
    cache::invalidate_prefix("inventory");
}
