# NetBar One-Line Windows Installer (per-user, no admin required)
# Usage: irm https://raw.githubusercontent.com/sh00von/netbar/main/install.ps1 | iex

$ErrorActionPreference = "Stop"

$repo = "sh00von/netbar"
$installDir = Join-Path $env:LOCALAPPDATA "Programs\NetBar"
$exePath = Join-Path $installDir "netbar.exe"

Write-Host "Fetching latest NetBar release..." -ForegroundColor Cyan
$release = Invoke-RestMethod -Uri "https://api.github.com/repos/$repo/releases/latest" -Headers @{ "User-Agent" = "NetBar-Installer" }
$version = $release.tag_name
$asset = $release.assets | Where-Object { $_.name -eq "netbar-x86_64-portable.exe" } | Select-Object -First 1

if (-not $asset) {
    throw "Could not find netbar-x86_64-portable.exe in release $version."
}

# Stop running instance if updating
Stop-Process -Name netbar -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

New-Item -ItemType Directory -Force -Path $installDir | Out-Null
Write-Host "Downloading NetBar $version..." -ForegroundColor Cyan
Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $exePath -UseBasicParsing

# Create Start Menu shortcut
$startMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\NetBar"
New-Item -ItemType Directory -Force -Path $startMenuDir | Out-Null
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut((Join-Path $startMenuDir "NetBar.lnk"))
$shortcut.TargetPath = $exePath
$shortcut.WorkingDirectory = $installDir
$shortcut.Description = "Ultra-lightweight network, CPU, and RAM monitor"
$shortcut.Save()

# Register Start with Windows
Set-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "NetBar" -Value "`"$exePath`""

Write-Host "Launching NetBar $version..." -ForegroundColor Green
Start-Process -FilePath $exePath
Write-Host "NetBar $version installed to $installDir and set to start with Windows." -ForegroundColor Green
