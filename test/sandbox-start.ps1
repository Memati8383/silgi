# Runs inside Windows Sandbox (see test/sandbox.ps1).
# Installs the harmless fake app, then starts Silgi.
$ErrorActionPreference = 'Stop'

Write-Host ''
Write-Host '  Silgi — isolated test environment' -ForegroundColor Cyan
Write-Host '  --------------------------------'

$fake = 'C:\SilgiTest\fake-app.ps1'
if (Test-Path $fake) {
    Write-Host '  Installing the fake test app…'
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $fake
} else {
    Write-Warning "Fake app script not found at $fake"
}

$exe = 'C:\Silgi\silgi-slint.exe'
if (-not (Test-Path $exe)) {
    Write-Warning "Silgi not found at $exe"
} else {
    Write-Host '  Starting Silgi…'
    Start-Process $exe
}

Write-Host ''
Write-Host '  Try: search for "Silgi Test App", uninstall it, then restore'
Write-Host '  the leftovers from the Quarantine view.'
Write-Host ''
Write-Host '  Useful paths:'
Write-Host '    %LOCALAPPDATA%\SilgiTestApp'
Write-Host '    %LOCALAPPDATA%\SilgiTestLeftover'
Write-Host '    HKCU\Software\SilgiTest'
Write-Host '    HKCU\Software\Microsoft\Windows\CurrentVersion\Run\SilgiTestAgent'
Write-Host ''
Write-Host '  Close the sandbox window to discard everything.' -ForegroundColor DarkGray
