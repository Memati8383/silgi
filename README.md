<p align="center">
  <img src="assets/silgi-icon.svg" width="120" alt="Silgi app icon">
</p>

<h1 align="center">Silgi</h1>

<p align="center">
  <strong>The eraser for Windows apps.</strong><br>
  A fast, safety-first, open-source uninstaller for Windows 10 and 11.
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4.svg" alt="Platform: Windows 10 and 11">
  <img src="https://img.shields.io/badge/Tauri-2-24C8DB.svg" alt="Tauri 2">
  <img src="https://img.shields.io/badge/Rust-2024-orange.svg" alt="Rust 2024">
  <img src="https://img.shields.io/badge/Vue-3-42B883.svg" alt="Vue 3">
</p>

---

Silgi is a modern Windows uninstaller built with a **Rust + Tauri 2** backend and a
**Vue 3 + TypeScript** interface. It finds programs across the registry, MSI, the Microsoft Store,
game launchers and package managers, removes them with the right silent switches, and then cleans up
what they leave behind.

By default every removal is **reversible**. Leftovers are moved to quarantine with their registry
data exported, so you can restore a program instead of guessing what a "deep clean" destroyed. When
you really want no traces left, an explicit **permanent cleanup** option deletes the approved items
without keeping a copy — clearly marked as irreversible.

> **Status:** `0.1.0` early preview. Built and tested on Windows 11 x64.

## The name

**Silgi** is Turkish for *eraser*. It is short, ASCII, readable in both Turkish and English, and it
describes exactly what the app does: remove a program cleanly, without leaving marks behind.

## Why another uninstaller?

Most uninstallers either stop at the vendor's uninstaller or delete leftovers permanently. Silgi does
three things differently:

- **Look first.** A plan is always prepared before anything runs: method, command, leftover list and
  warnings. You approve the plan, not a black box.
- **Move, don't delete.** Files go to a quarantine folder inside Silgi's data directory. Registry keys
  are exported to `.reg` first. Restoring a session puts everything back. If you need a truly
  leftover-free machine, the permanent cleanup mode erases the same verified items without keeping
  a copy.
- **Stay local.** No telemetry, no accounts, no background service, no network calls. A single
  portable executable and a small data folder.

## Features

### Library

| Feature | What it does |
| --- | --- |
| **Apps** | One inventory for 32/64-bit registry entries (HKLM + HKCU), MSI products, Microsoft Store packages, Steam, Epic, EA, GOG, Battle.net and Riot games, plus Scoop and Chocolatey packages. |
| **Portable apps** | Detects portable applications in user folders and lets you remove them safely. |
| **Search & sort** | Filter by name or publisher, sort by size, version or install date; icons are extracted and cached. |
| **Leftovers** | Scans install folders, Start Menu and desktop shortcuts, registry keys and values, `Run`/`RunOnce` entries, services, scheduled tasks, prefetch and firewall rules after an uninstall. Every item carries evidence and a confidence level. |

### System

| Feature | What it does |
| --- | --- |
| **Startup** | Lists `Run`/`RunOnce` values, Startup-folder items, services and scheduled tasks with enable/disable toggles. |
| **Windows features** | Enumerates optional features and can enable or disable them through DISM. |
| **Updates** | Lists installed Windows updates and can uninstall a specific KB. |
| **Browser extensions** | Reads Chrome, Edge, Brave and Vivaldi profiles (including multiple profiles) and can enable or disable extensions. |
| **Package managers** | Shows Scoop and Chocolatey packages and uninstalls them through their own package manager. |

### Safety

| Feature | What it does |
| --- | --- |
| **Plan preview** | Shows exactly what will run and what will be touched before execution. |
| **Quarantine** | Moves files and registry data into a dated session; restore or delete later from the UI or CLI. |
| **Permanent cleanup** | An explicit, opt-in mode that deletes the same verified leftovers without quarantine. Marked irreversible in the UI and CLI. |
| **Restore point** | Optionally creates a Windows System Restore checkpoint before removal. |
| **Protected paths** | Refuses to touch Windows, Program Files, user-profile roots, and Silgi's own executable and data directories. |
| **History** | Keeps the last 500 removals with status, exit code, duration and quarantine session. |

### Interface

- Turkish and English, switchable at runtime.
- Light, dark and system themes.
- Fluent-inspired layout with a custom line-icon set and a bespoke eraser brand mark.
- Keyboard-friendly dialogs and live progress during uninstall.

## How removal works

1. **Inventory** collects an app entry with its uninstall string, quiet switches, product code,
   install location, publisher and icon.
2. **Plan** detects the installer family (Inno Setup, NSIS, InstallShield, Squirrel, WiX Burn, MSI,
   Store, Steam) and builds the command with the correct silent flags (`/VERYSILENT`, `/S`, `/qn`,
   etc.).
3. **Execute** runs the uninstaller, streams progress, captures output, checks the exit code and
   verifies that the registry entry is gone. Reboot requirements are reported, not forced.
4. **Scan** looks for leftovers using names, publishers, install paths and registry evidence. Low
   confidence matches are marked, not silently selected.
5. **Clean** either moves the approved items into a quarantine session (registry keys exported with
   `reg export`, restorable at any time) or, in permanent cleanup mode, deletes them outright. Both
   modes apply the same protected-path and protected-registry checks.

## Performance

Inventory and system scans are the expensive part of an uninstaller, so Silgi runs independent
sources in parallel and caches the result on disk for a short time:

- Registry, Store, Steam, Scoop, Chocolatey and portable-app scans run concurrently.
- Startup services/tasks and leftover services/tasks run alongside the fast registry and filesystem
  checks instead of blocking them.
- Inventory is cached for 10 minutes; startup, updates, extensions and packages for 5–10 minutes.
  Every refresh button, uninstall and toggle bypasses or invalidates the relevant cache, so manual
  actions always see fresh data.

Measured on Windows 11 x64 (release build, ~395 raw app entries, 30 startup entries):

| Operation | Time |
| --- | --- |
| App list, warm cache | ~50 ms |
| App list, cold scan | ~2.2 s |
| Startup list, warm cache | ~50 ms |
| Startup list, cold scan | ~1.6 s |
| Leftover scan after uninstall | ~1.8 s |

Run `cargo run --release --example inventory-bench` in `src-tauri` to reproduce the numbers.

## Requirements

- **Windows 10 or 11, x64.** WebView2 is required and is present by default on Windows 11 and current
  Windows 10.
- **To build:** Node.js 20+, Rust with the MSVC toolchain, Visual Studio C++ Build Tools and the
  Windows SDK.

## Install

Prebuilt binaries are produced by `npm run tauri build`:

| Output | Purpose |
| --- | --- |
| `src-tauri\target\release\silgi.exe` | Portable single executable |
| `src-tauri\target\release\bundle\nsis\Silgi_*_x64-setup.exe` | NSIS installer |
| `src-tauri\target\release\bundle\msi\Silgi_*_x64_en-US.msi` | MSI installer |

Official installers will be attached to GitHub Releases once the first public build is published.

## Build from source

```powershell
git clone https://github.com/Memati8383/silgi.git
cd silgi

npm install
npm run tauri build
```

For development:

```powershell
npm run tauri dev
```

The frontend can also be built on its own with `npm run build`; the Rust workspace is checked with
`cargo check --manifest-path src-tauri\Cargo.toml`.

## Portable mode

Create an empty file named `portable.flag` next to `silgi.exe`. Settings, history, icons, logs and
quarantine are then stored in `data\` beside the executable instead of `%LOCALAPPDATA%\Silgi`.

```powershell
New-Item -ItemType File .\portable.flag
```

## Command line

The CLI is a separate binary:

```powershell
cargo build --release --bin silgi-cli --manifest-path src-tauri\Cargo.toml
```

```text
silgi-cli list [query]                     list installed applications
silgi-cli scan <app>                       scan leftovers for an application
silgi-cli uninstall <app> [flags]          uninstall an application
        --yes                              do not ask for confirmation
        --quiet                            use the silent uninstall path
        --no-restore-point                 skip the System Restore checkpoint
        --keep-leftovers                   do not scan for leftovers
        --clean                            scan and quarantine leftovers
        --purge-leftovers                  delete leftovers permanently (irreversible)
silgi-cli quarantine                       list quarantine sessions
silgi-cli restore <session>                restore a quarantine session
silgi-cli history                          show removal history
silgi-cli info                             environment and path information
```

An app can be selected by id, exact name or a name fragment.

## Data locations

| Path | Contents |
| --- | --- |
| `%LOCALAPPDATA%\Silgi\settings.json` | language, theme and behavior settings |
| `%LOCALAPPDATA%\Silgi\history.json` | removal history (bounded to 500 entries) |
| `%LOCALAPPDATA%\Silgi\quarantine\` | quarantined files and exported `.reg` data |
| `%LOCALAPPDATA%\Silgi\icons\` | cached application icons |
| `%LOCALAPPDATA%\Silgi\logs\` | temporary uninstaller logs |
| `%LOCALAPPDATA%\Silgi\disabled-startup.json` | startup entries disabled by Silgi |
| `%LOCALAPPDATA%\Silgi\rules-cache.json` | cached leftover rules |
| `%LOCALAPPDATA%\Silgi\cache-*.json` | short-lived scan caches (inventory, startup, updates, ...) |

Deleting this folder resets Silgi to a clean first-run state. In portable mode the same layout lives
under `<exe folder>\data\`.

## Project layout

```text
src/                        Vue 3 + TypeScript frontend
  views/                    Apps, Leftovers, Startup, Quarantine, Settings, ...
  components/               BrandMark, Icon, UninstallDialog, ToggleSwitch
  api.ts                    typed wrappers around Tauri commands
  i18n.ts                   Turkish and English dictionaries

src-tauri/src/
  core/inventory/           registry, MSI, Store, games, packages, portable,
                            features, updates, extensions
  core/uninstall.rs         plan building, execution, verification
  core/junk.rs              leftover scanner
  core/quarantine.rs        quarantine, permanent purge, restore and delete
  core/startup.rs           startup entries
  core/safety.rs            protected-path checks
  core/commands.rs          Tauri command surface
  bin/silgi-cli.rs          command-line front end

assets/                     source artwork for the app icon
test/                       fake app fixture, CDP UI flow, sandbox scripts
docs/                       research notes and test environment guide
```

## Testing

`test/fake-app.ps1` installs a harmless fake application (files, registry key, `Run` entry and a
leftover folder) that can be uninstalled and restored without touching real software.

```powershell
powershell -ExecutionPolicy Bypass -File test\fake-app.ps1
.\src-tauri\target\release\silgi.exe

powershell -ExecutionPolicy Bypass -File test\fake-app.ps1 -Remove
```

`test/ui-flow.mjs` drives the real WebView2 UI over the Chrome DevTools Protocol.
`docs/TEST-ORTAMI.md` describes the isolated Windows Sandbox workflow used for end-to-end checks.

## Contributing

Issues and pull requests are welcome. Please keep the safety model intact: new removal paths must
build a plan first, protect system locations, and prefer quarantine over permanent deletion.

Before opening a pull request:

```powershell
npm run build
cargo check --manifest-path src-tauri\Cargo.toml
```

## License

MIT — see [LICENSE](LICENSE).

Silgi is not affiliated with Microsoft. Use it at your own risk, and always review the plan before
removing an application.

---

## Türkçe özet

**Silgi**, Windows 10/11 için Rust + Tauri 2 ve Vue 3 ile yazılmış, açık kaynak bir uygulama
kaldırıcıdır. Kayıt defteri, MSI, Microsoft Store, oyun mağazaları ve paket yöneticilerindeki
uygulamaları bulur; doğru sessiz kaldırma komutlarıyla kaldırır ve geride kalan dosya, kısayol,
kayıt defteri kaydı, servis ve görevleri tarar.

Varsayılan ilke **hiçbir şeyin kalıcı olarak silinmemesidir**: kalıntılar karantinaya taşınır, kayıt
defteri verisi `.reg` olarak dışa aktarılır ve tek tıkla geri yüklenebilir. Tamamen kalıntısız bir
sistem isteyenler için, aynı güvenlik kontrollerinden geçen **kalıcı temizlik** seçeneği de vardır;
bu mod kopya tutmadan siler ve arayüzde/CLI'da geri alınamaz olarak işaretlenir. Kaldırma öncesinde
plan gösterilir; Windows, Program Files, kullanıcı profili kökleri ve Silgi'nin kendi dizinleri korunur.

Arayüz Türkçe ve İngilizce, açık/koyu/sistem temalıdır. Telemetri yoktur, ağ çağrısı yapılmaz.
Derlemek için `npm install` ve `npm run tauri build` yeterlidir.
