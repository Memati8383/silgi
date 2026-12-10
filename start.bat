@echo off
setlocal
cd /d "%~dp0"

echo Silgi (Slint) baslatiliyor...
cargo run --manifest-path src-tauri\Cargo.toml --bin silgi-slint
if errorlevel 1 (
    echo Uygulama baslatilirken hata olustu.
    pause
    exit /b 1
)
