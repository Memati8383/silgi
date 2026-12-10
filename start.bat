@echo off
setlocal EnableExtensions
chcp 65001 >nul
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
    echo [HATA] Rust/Cargo bulunamadi. Lutfen https://rustup.rs adresinden Rust kurun.
    pause
    exit /b 1
)

set "MODE=%~1"
if /i "%MODE%"=="cli" goto :run_cli
if /i "%MODE%"=="build" goto :run_build

echo Silgi (Slint) baslatiliyor...
cargo run --manifest-path src-tauri\Cargo.toml --bin silgi-slint
if errorlevel 1 goto :fail
exit /b 0

:run_cli
echo Silgi (CLI) baslatiliyor...
cargo run --manifest-path src-tauri\Cargo.toml --bin silgi-cli -- %2 %3 %4 %5 %6 %7 %8 %9
if errorlevel 1 goto :fail
exit /b 0

:run_build
echo Rust (release) derleniyor...
cargo build --manifest-path src-tauri\Cargo.toml --release
if errorlevel 1 goto :fail
echo Derleme basariyla tamamlandi.
pause
exit /b 0

:fail
echo.
echo [HATA] Islem sirasinda bir hata olustu (cikis kodu: %errorlevel%).
pause
exit /b 1
