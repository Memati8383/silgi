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
if not "%MODE%"=="" goto :dispatch

echo ========================================
echo   Silgi - Baslatma Menusu
echo ========================================
echo   [1] Tauri + Vue Gelistirme Modu (npm run tauri dev)
echo   [2] Slint Masaustu Arayuzu (silgi-slint)
echo   [3] Komut Satiri Araci (silgi-cli)
echo   [4] Release Derleme (npm run build + cargo build --release)
echo   [0] Cikis
echo.
choice /c 12340 /n /m "Seciminiz [1-4, 0]: "
if errorlevel 5 exit /b 0
if errorlevel 4 set "MODE=build" & goto :dispatch
if errorlevel 3 set "MODE=cli" & goto :dispatch
if errorlevel 2 set "MODE=slint" & goto :dispatch
if errorlevel 1 set "MODE=tauri" & goto :dispatch

:dispatch
if /i "%MODE%"=="tauri" goto :run_tauri
if /i "%MODE%"=="slint" goto :run_slint
if /i "%MODE%"=="cli" goto :run_cli
if /i "%MODE%"=="build" goto :run_build

echo [HATA] Gecersiz mod: %MODE%
echo Kullanim: start.bat [tauri^|slint^|cli^|build]
exit /b 1

:run_tauri
where npm >nul 2>nul
if errorlevel 1 (
    echo [HATA] Node.js / npm bulunamadi.
    pause
    exit /b 1
)
if not exist "node_modules" (
    echo node_modules bulunamadi, npm install calistiriliyor...
    call npm install
    if errorlevel 1 goto :fail
)
echo Silgi (Tauri + Vue) baslatiliyor...
call npm run tauri dev
if errorlevel 1 goto :fail
exit /b 0

:run_slint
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
where npm >nul 2>nul
if errorlevel 1 (
    echo [HATA] Node.js / npm bulunamadi.
    pause
    exit /b 1
)
if not exist "node_modules" (
    call npm install
    if errorlevel 1 goto :fail
)
echo Frontend derleniyor...
call npm run build
if errorlevel 1 goto :fail
echo Rust backend (release) derleniyor...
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
