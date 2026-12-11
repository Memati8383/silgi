use silgi_lib::core::inventory::{
    extensions, features, packages, portable, registry, steam, store,
};
use silgi_lib::core::models::Settings;
use silgi_lib::core::{icons, startup};
use std::time::Instant;

fn timed<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let value = f();
    println!(
        "{label:<24} {:>8.1} ms",
        start.elapsed().as_secs_f64() * 1000.0
    );
    value
}

fn main() {
    let mut apps = timed("registry", registry::read_registry_apps);
    println!("  registry apps: {}", apps.len());

    let store_apps = timed("store", store::read_store_apps);
    println!("  store apps: {}", store_apps.len());
    apps.extend(store_apps);

    let steam_apps = timed("steam", steam::read_steam_apps);
    println!("  steam apps: {}", steam_apps.len());
    apps.extend(steam_apps);

    let scoop = timed("scoop", packages::read_scoop_apps);
    println!("  scoop apps: {}", scoop.len());
    apps.extend(scoop);

    let choco = timed("chocolatey", packages::read_chocolatey_apps);
    println!("  choco apps: {}", choco.len());
    apps.extend(choco);

    let known: Vec<String> = apps
        .iter()
        .filter_map(|app| app.install_location.clone())
        .collect();
    let portable_apps = timed("portable", || portable::read_portable_apps(&known));
    println!("  portable apps: {}", portable_apps.len());
    apps.extend(portable_apps);

    let start = Instant::now();
    icons::attach_icons(&mut apps);
    println!(
        "{:<24} {:>8.1} ms",
        "icons",
        start.elapsed().as_secs_f64() * 1000.0
    );

    let settings = Settings::default();
    let start = Instant::now();
    let all = silgi_lib::core::inventory::list_apps(&settings);
    println!(
        "{:<24} {:>8.1} ms ({} apps)",
        "list_apps total",
        start.elapsed().as_secs_f64() * 1000.0,
        all.len()
    );

    silgi_lib::core::inventory::invalidate_cache();
    let start = Instant::now();
    let cached = silgi_lib::core::inventory::list_apps_cached(&settings, false);
    println!(
        "{:<24} {:>8.1} ms ({} apps)",
        "inventory cached cold",
        start.elapsed().as_secs_f64() * 1000.0,
        cached.len()
    );
    let start = Instant::now();
    let cached = silgi_lib::core::inventory::list_apps_cached(&settings, false);
    println!(
        "{:<24} {:>8.1} ms ({} apps)",
        "inventory cached warm",
        start.elapsed().as_secs_f64() * 1000.0,
        cached.len()
    );

    if let Some(app) = all.iter().find(|app| app.name == "Silgi Test App") {
        let leftovers = timed("scan_leftovers", || {
            silgi_lib::core::junk::scan_leftovers(app, &all, true)
        });
        println!("  leftover items: {}", leftovers.len());
    }

    let startup_entries = timed("startup", startup::list_startup);
    println!("  startup entries: {}", startup_entries.len());

    let feature_entries = timed("features", features::list_features);
    println!(
        "  feature entries: {}",
        feature_entries.map(|items| items.len()).unwrap_or(0)
    );

    let update_entries = timed("updates", features::list_updates);
    println!(
        "  update entries: {}",
        update_entries.map(|items| items.len()).unwrap_or(0)
    );

    let extension_entries = timed("extensions", extensions::list_extensions);
    println!("  extension entries: {}", extension_entries.len());

    let package_entries = timed("packages", packages::list_packages);
    println!("  package entries: {}", package_entries.len());
}
