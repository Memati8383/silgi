param(
    [switch]$Remove
)

$ErrorActionPreference = 'Stop'
$root = Join-Path $env:LOCALAPPDATA 'SilgiTestApp'
$uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SilgiTestApp'
$leftoverKey = 'HKCU:\Software\SilgiTest'
$leftoverDir = Join-Path $env:LOCALAPPDATA 'SilgiTestLeftover'
$startupKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'

if ($Remove) {
    Remove-Item $uninstallKey -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item $leftoverKey -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item $leftoverDir -Recurse -Force -ErrorAction SilentlyContinue
    Remove-ItemProperty $startupKey -Name 'SilgiTestAgent' -ErrorAction SilentlyContinue
    Write-Host 'Silgi test app removed.'
    exit 0
}

New-Item $root -ItemType Directory -Force | Out-Null
Set-Content (Join-Path $root 'app.txt') 'Silgi fake application payload'
Set-Content (Join-Path $root 'SilgiTest.exe.txt') 'not a real exe'

# The uninstaller deliberately leaves the install folder and the extra
# leftovers behind so the leftover scanner and quarantine flow can be tested.
# It only removes its own Add/Remove Programs entry and exits cleanly.
$uninstaller = Join-Path $root 'uninstall.cmd'
@'
@echo off
reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\SilgiTestApp" /f >nul 2>&1
exit /b 0
'@ | Set-Content -Path $uninstaller -Encoding ASCII

New-Item $uninstallKey -Force | Out-Null
Set-ItemProperty $uninstallKey -Name 'DisplayName' -Value 'Silgi Test App'
Set-ItemProperty $uninstallKey -Name 'DisplayVersion' -Value '1.2.3'
Set-ItemProperty $uninstallKey -Name 'Publisher' -Value 'Silgi Test Publisher'
Set-ItemProperty $uninstallKey -Name 'InstallLocation' -Value $root
Set-ItemProperty $uninstallKey -Name 'UninstallString' -Value ('"{0}"' -f $uninstaller)
Set-ItemProperty $uninstallKey -Name 'DisplayIcon' -Value (Join-Path $root 'app.txt')
Set-ItemProperty $uninstallKey -Name 'EstimatedSize' -Value 2048 -Type DWord
Set-ItemProperty $uninstallKey -Name 'InstallDate' -Value '20240131'

New-Item $leftoverKey -Force | Out-Null
Set-ItemProperty $leftoverKey -Name 'InstallPath' -Value $root
New-Item $leftoverDir -ItemType Directory -Force | Out-Null
Set-Content (Join-Path $leftoverDir 'cache.bin') 'leftover cache'

Set-ItemProperty $startupKey -Name 'SilgiTestAgent' -Value ('"{0}" /background' -f (Join-Path $root 'agent.exe'))

Write-Host "Silgi test app installed at $root"
Write-Host "Uninstall key: $uninstallKey"
Write-Host "Leftovers: $leftoverDir, $leftoverKey"
Write-Host "Startup: $startupKey\SilgiTestAgent"
