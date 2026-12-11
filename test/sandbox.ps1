# Builds (unless -NoBuild) and launches Windows Sandbox with Silgi mapped in.
# Requires: Windows 11 Pro/Enterprise, the "Windows Sandbox" optional feature,
# and an elevated PowerShell session (Windows Sandbox itself needs elevation).
param(
    [switch]$NoBuild,
    [switch]$DebugBuild
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$profileDir = if ($DebugBuild) { 'debug' } else { 'release' }
$outDir = Join-Path $root "src-tauri\target\$profileDir"
$exe = Join-Path $outDir 'silgi-slint.exe'

function Test-SandboxFeature {
    try {
        $feature = Get-WindowsOptionalFeature -Online -FeatureName 'Containers-DisposableClientVM' -ErrorAction Stop
        return $feature.State -eq 'Enabled'
    } catch {
        return $false
    }
}

if (-not (Test-SandboxFeature)) {
    Write-Host 'Windows Sandbox is not enabled.' -ForegroundColor Yellow
    Write-Host 'Enable it in an elevated PowerShell, then reboot:'
    Write-Host ''
    Write-Host '  Enable-WindowsOptionalFeature -Online -FeatureName Containers-DisposableClientVM -All'
    Write-Host ''
    exit 1
}

if (-not $NoBuild -and -not (Test-Path $exe)) {
    Write-Host "Silgi not built yet at $exe" -ForegroundColor Yellow
    Write-Host 'Run: cargo build --release --bin silgi-slint'
    exit 1
}

if (-not (Test-Path $exe)) {
    Write-Host "Missing $exe" -ForegroundColor Red
    exit 1
}

function Escape-Xml([string]$value) {
    return $value.Replace('&', '&amp;').Replace('<', '&lt;').Replace('>', '&gt;').Replace('"', '&quot;')
}

$wsb = @"
<Configuration>
  <Networking>Default</Networking>
  <MappedFolders>
    <MappedFolder>
      <HostFolder>$(Escape-Xml $outDir)</HostFolder>
      <SandboxFolder>C:\Silgi</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
    <MappedFolder>
      <HostFolder>$(Escape-Xml $PSScriptRoot)</HostFolder>
      <SandboxFolder>C:\SilgiTest</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
  </MappedFolders>
  <LogonCommand>
    <Command>powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\SilgiTest\sandbox-start.ps1</Command>
  </LogonCommand>
</Configuration>
"@

$file = Join-Path $env:TEMP 'silgi-sandbox.wsb'
Set-Content -Path $file -Value $wsb -Encoding UTF8
Write-Host "Launching Windows Sandbox with $exe" -ForegroundColor Cyan
Start-Process $file
