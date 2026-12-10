@echo off
setlocal
cd /d "%~dp0"

if not exist "node_modules" (
    echo node_modules bulunamadi, bagimliliklar yukleniyor...
    call npm install
    if errorlevel 1 (
        echo npm install basarisiz oldu.
        pause
        exit /b 1
    )
)

echo Silgi baslatiliyor...
call npm run tauri dev
if errorlevel 1 (
    echo Uygulama baslatilirken hata olustu.
    pause
    exit /b 1
)
