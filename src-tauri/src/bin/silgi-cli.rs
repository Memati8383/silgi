use silgi_lib::core::models::{AppEntry, Settings, UninstallOptions};
use silgi_lib::core::{inventory, paths, quarantine, safety, settings, uninstall};
use std::io::{self, Write};

fn print_help() {
    println!(
        "Silgi CLI {}

Kullanım:
  silgi-cli list [arama]              Kurulu uygulamaları listele
  silgi-cli scan <uygulama>           Kalıntıları tara
  silgi-cli uninstall <uygulama>      Uygulamayı kaldır
        --yes                       Onay istemeden çalıştır
        --quiet                     Sessiz kaldırma
        --no-restore-point          Geri yükleme noktası oluşturma
        --keep-leftovers            Kalıntıları tarama/karantinaya alma
        --clean                     Kalıntıları bulup karantinaya al
        --purge-leftovers           Kalıntıları kalıcı olarak sil (geri alınamaz)
  silgi-cli quarantine                Karantina oturumlarını listele
  silgi-cli restore <oturum>          Karantina oturumunu geri yükle
  silgi-cli history                   Kaldırma geçmişini göster
  silgi-cli info                      Ortam bilgisi

Uygulama; kimlik, tam ad veya ad parçası ile seçilebilir.",
        env!("CARGO_PKG_VERSION")
    );
}

fn human_size(bytes: Option<u64>) -> String {
    let Some(bytes) = bytes else {
        return "-".into();
    };
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes, UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn find_app<'a>(apps: &'a [AppEntry], query: &str) -> Option<&'a AppEntry> {
    let query_lower = query.to_ascii_lowercase();
    apps.iter()
        .find(|app| app.id.eq_ignore_ascii_case(query))
        .or_else(|| apps.iter().find(|app| app.name.eq_ignore_ascii_case(query)))
        .or_else(|| {
            apps.iter()
                .find(|app| app.name.to_ascii_lowercase().contains(&query_lower))
        })
        .or_else(|| {
            apps.iter().find(|app| {
                format!("{} {}", app.name, app.publisher.as_deref().unwrap_or(""))
                    .to_ascii_lowercase()
                    .contains(&query_lower)
            })
        })
}

fn load_apps(cfg: &Settings) -> Vec<AppEntry> {
    inventory::list_apps(cfg)
}

fn cmd_list(query: Option<&str>) {
    let cfg = settings::load();
    let apps = load_apps(&cfg);
    let query = query.map(|value| value.to_ascii_lowercase());
    println!("{:<44} {:<10} {:<12} Kimlik", "Ad", "Sürüm", "Boyut");
    println!("{}", "-".repeat(110));
    for app in apps {
        if let Some(query) = query.as_deref() {
            let haystack = format!(
                "{} {} {}",
                app.name,
                app.publisher.as_deref().unwrap_or(""),
                app.id
            )
            .to_ascii_lowercase();
            if !haystack.contains(query) {
                continue;
            }
        }
        let name = if app.name.chars().count() > 42 {
            format!("{}…", app.name.chars().take(41).collect::<String>())
        } else {
            app.name.clone()
        };
        println!(
            "{:<44} {:<10} {:<12} {}",
            name,
            app.version.as_deref().unwrap_or("-"),
            human_size(app.size_bytes),
            app.id
        );
    }
}

fn cmd_scan(query: &str) {
    let cfg = settings::load();
    let apps = load_apps(&cfg);
    let Some(app) = find_app(&apps, query) else {
        eprintln!("Uygulama bulunamadı: {query}");
        std::process::exit(2);
    };
    let items = silgi_lib::core::junk::scan_leftovers(app, &apps, cfg.deep_registry_scan);
    println!("{} için {} kalıntı:", app.name, items.len());
    for item in items {
        println!(
            "  [{}] {:<18} {:<10} {}",
            if item.protected {
                "korumalı"
            } else {
                "hazır"
            },
            format!("{:?}", item.kind).to_ascii_lowercase(),
            format!("{:?}", item.confidence).to_ascii_lowercase(),
            item.path
        );
        println!("      kanıt: {} | {}", item.evidence, item.reason);
    }
}

fn cmd_uninstall(
    query: &str,
    yes: bool,
    quiet: bool,
    restore_point: bool,
    keep_leftovers: bool,
    clean: bool,
    purge: bool,
) {
    let cfg = settings::load();
    let apps = load_apps(&cfg);
    let Some(app) = find_app(&apps, query).cloned() else {
        eprintln!("Uygulama bulunamadı: {query}");
        std::process::exit(2);
    };
    let plan = uninstall::build_plan(&app, &apps, &cfg);
    println!("{}", app.name);
    println!("  yöntem : {:?}", plan.method);
    if let Some(command) = &plan.command {
        println!("  komut  : {command}");
    }
    for warning in &plan.warnings {
        println!("  uyarı  : {warning}");
    }
    if !yes {
        print!("Devam edilsin mi? [e/H] ");
        let _ = io::stdout().flush();
        let mut answer = String::new();
        io::stdin().read_line(&mut answer).ok();
        if !matches!(
            answer.trim().to_ascii_lowercase().as_str(),
            "e" | "y" | "evet" | "yes"
        ) {
            println!("İptal edildi.");
            return;
        }
    }
    let options = UninstallOptions {
        quiet,
        create_restore_point: restore_point,
        scan_leftovers: !keep_leftovers,
        remove_leftovers: clean || purge,
        purge_leftovers: purge,
        deep_registry_scan: cfg.deep_registry_scan,
    };
    let result = uninstall::run(&app, &apps, &options, |event| {
        print!("\r[{:>3.0}%] {:<70}", event.percent * 100.0, event.message);
        let _ = io::stdout().flush();
    });
    println!();
    println!("durum: {} — {}", result.status, result.message);
    if let Some(code) = result.exit_code {
        println!("çıkış kodu: {code}");
    }
    if result.reboot_required {
        println!("not: yeniden başlatma gerekebilir");
    }
    if let Some(session) = &result.quarantine_session {
        println!("karantina: {session}  (silgi-cli restore {session})");
    }
    if result.purged_count > 0 {
        println!(
            "kalıcı silinen: {} öğe ({})",
            result.purged_count,
            human_size(Some(result.purged_bytes))
        );
    }
    if !result.leftovers.is_empty() {
        println!("kalıntılar:");
        for item in &result.leftovers {
            println!(
                "  {:<18} {}",
                format!("{:?}", item.kind).to_ascii_lowercase(),
                item.path
            );
        }
    }
    if !result.log.trim().is_empty() {
        println!("günlük:\n{}", result.log.trim());
    }
}

fn cmd_quarantine() {
    let sessions = quarantine::list_sessions();
    if sessions.is_empty() {
        println!("Karantina boş.");
        return;
    }
    for session in sessions {
        println!(
            "{}  {:<32} {:>4} öğe  {:>10}  {}",
            session.id,
            session.app_name,
            session.item_count,
            human_size(Some(session.size_bytes)),
            if session.restored {
                "geri yüklendi"
            } else {
                ""
            }
        );
    }
}

fn cmd_restore(id: &str) {
    match quarantine::restore(id) {
        Ok(warnings) => {
            println!("Oturum geri yüklendi: {id}");
            for warning in warnings {
                println!("  uyarı: {warning}");
            }
        }
        Err(error) => {
            eprintln!("Geri yükleme başarısız: {error}");
            std::process::exit(1);
        }
    }
}

fn cmd_history() {
    let entries = settings::load_history();
    if entries.is_empty() {
        println!("Geçmiş boş.");
        return;
    }
    for entry in entries {
        println!(
            "{}  {:<30} {:<10} {:>4} öğe  {}",
            entry.created_at, entry.app_name, entry.status, entry.item_count, entry.app_id
        );
    }
}

fn cmd_info() {
    let settings = settings::load();
    println!("Silgi CLI {}", env!("CARGO_PKG_VERSION"));
    println!(
        "yönetici : {}",
        if safety::is_elevated() {
            "evet"
        } else {
            "hayır"
        }
    );
    println!("veri     : {}", paths::data_dir().display());
    println!("dil      : {}", settings.language);
    println!("mağaza   : {}", settings.include_store);
    println!("taşınabilir: {}", settings.include_portable);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first().map(|value| value.as_str()) else {
        print_help();
        return;
    };
    let rest = &args[1..];
    match command {
        "help" | "-h" | "--help" => print_help(),
        "list" | "ls" => cmd_list(rest.first().map(|value| value.as_str())),
        "scan" => {
            let Some(query) = rest.first() else {
                eprintln!("Kullanım: silgi-cli scan <uygulama>");
                std::process::exit(2);
            };
            cmd_scan(query);
        }
        "uninstall" | "remove" => {
            let Some(query) = rest.first().filter(|value| !value.starts_with("--")) else {
                eprintln!(
                    "Kullanım: silgi-cli uninstall <uygulama> [--yes] [--quiet] [--clean|--purge-leftovers]"
                );
                std::process::exit(2);
            };
            let flags: Vec<&str> = rest.iter().map(|value| value.as_str()).collect();
            cmd_uninstall(
                query,
                flags.contains(&"--yes"),
                flags.contains(&"--quiet"),
                !flags.contains(&"--no-restore-point"),
                flags.contains(&"--keep-leftovers"),
                flags.contains(&"--clean") || flags.contains(&"--purge-leftovers"),
                flags.contains(&"--purge-leftovers"),
            );
        }
        "quarantine" | "q" => cmd_quarantine(),
        "restore" => {
            let Some(id) = rest.first() else {
                eprintln!("Kullanım: silgi-cli restore <oturum>");
                std::process::exit(2);
            };
            cmd_restore(id);
        }
        "history" => cmd_history(),
        "info" => cmd_info(),
        other => {
            eprintln!("Bilinmeyen komut: {other}");
            print_help();
            std::process::exit(2);
        }
    }
}
