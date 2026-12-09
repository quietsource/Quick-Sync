<#
.SYNOPSIS
    Installs Quick Sync Files and the Quick Sync CLI (cpc) for the current Windows user.
    - Installs binaries to %LOCALAPPDATA%\QuickSync\bin
    - Adds %LOCALAPPDATA%\QuickSync\bin to User PATH
    - Creates a Start Menu shortcut (and optional Desktop shortcut)
    - Registers Quick Sync Files in Windows Apps & Features (Add/Remove Programs) with an uninstaller
.EXAMPLE
    .\installer\install-windows.ps1
    .\installer\install-windows.ps1 -DesktopShortcut
#>
param(
    [switch]$DesktopShortcut,
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"

$AppName = "Quick Sync Files"
$AppVersion = "0.2.0"
$Publisher = "quietsource"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$BinSource = Join-Path $RepoRoot ".tools\bin"
$IconSource = Join-Path $RepoRoot "apps\quicksync-files\src-tauri\icons\icon.ico"

# Ensure release binaries exist (build if missing and -SkipBuild not set)
$CpcSrc = Join-Path $BinSource "cpc.exe"
$AppSrc = Join-Path $BinSource "quicksync-files.exe"
if ((-not (Test-Path $CpcSrc)) -or (-not (Test-Path $AppSrc))) {
    if ($SkipBuild) {
        throw "Binaries not found in $BinSource. Run .\scripts\build.ps1 first."
    }
    Write-Host "Binaries not found in .tools\bin — building release binaries first..." -ForegroundColor Cyan
    & (Join-Path $RepoRoot "scripts\build.ps1")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

$InstallRoot = Join-Path $env:LOCALAPPDATA "QuickSync"
$InstallBin = Join-Path $InstallRoot "bin"
New-Item -ItemType Directory -Force -Path $InstallBin | Out-Null

Write-Host "Installing $AppName v$AppVersion ($Publisher)..." -ForegroundColor Cyan

# 0. Close any running Quick Sync Files instance so binaries can be updated cleanly
$running = Get-Process -Name "quicksync-files" -ErrorAction SilentlyContinue
if ($running) {
    $running | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 500
}

# 1. Copy binaries, icon, and uninstaller
Copy-Item -Force $CpcSrc (Join-Path $InstallBin "cpc.exe")
Copy-Item -Force $AppSrc (Join-Path $InstallBin "quicksync-files.exe")
if (Test-Path $IconSource) {
    Copy-Item -Force $IconSource (Join-Path $InstallRoot "icon.ico")
}
$UninstallScript = Join-Path $InstallRoot "uninstall.ps1"
Copy-Item -Force (Join-Path $PSScriptRoot "uninstall-windows.ps1") $UninstallScript
Write-Host "  + Copied binaries to $InstallBin" -ForegroundColor Green

# 2. Add to User PATH directly via HKCU:\Environment (instant, never hangs on WM_SETTINGCHANGE)
$EnvRegPath = "HKCU:\Environment"
$UserPath = (Get-ItemProperty -Path $EnvRegPath -Name "Path" -ErrorAction SilentlyContinue).Path
if (-not $UserPath) { $UserPath = "" }
$PathParts = $UserPath.Split(";") | Where-Object { $_ -ne "" }
if ($PathParts -notcontains $InstallBin) {
    $NewPath = ($PathParts + $InstallBin) -join ";"
    Set-ItemProperty -Path $EnvRegPath -Name "Path" -Value $NewPath -Type ExpandString
    Write-Host "  + Added $InstallBin to User PATH" -ForegroundColor Green
} else {
    Write-Host "  = $InstallBin already in User PATH" -ForegroundColor DarkGray
}

# 3. Create Start Menu shortcut (and optional Desktop shortcut)
$WshShell = New-Object -ComObject WScript.Shell
$StartMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$StartShortcutPath = Join-Path $StartMenuDir "$AppName.lnk"
$Shortcut = $WshShell.CreateShortcut($StartShortcutPath)
$Shortcut.TargetPath = Join-Path $InstallBin "quicksync-files.exe"
$Shortcut.WorkingDirectory = $InstallBin
$Shortcut.Description = "Quick Sync Files — Blazing-fast file explorer powered by Quick Sync"
if (Test-Path (Join-Path $InstallRoot "icon.ico")) {
    $Shortcut.IconLocation = (Join-Path $InstallRoot "icon.ico")
}
$Shortcut.Save()
Write-Host "  + Created Start Menu entry: $StartShortcutPath" -ForegroundColor Green

if ($DesktopShortcut) {
    $DesktopPath = [Environment]::GetFolderPath("Desktop")
    $DesktopLnk = Join-Path $DesktopPath "$AppName.lnk"
    $DShortcut = $WshShell.CreateShortcut($DesktopLnk)
    $DShortcut.TargetPath = Join-Path $InstallBin "quicksync-files.exe"
    $DShortcut.WorkingDirectory = $InstallBin
    if (Test-Path (Join-Path $InstallRoot "icon.ico")) {
        $DShortcut.IconLocation = (Join-Path $InstallRoot "icon.ico")
    }
    $DShortcut.Save()
    Write-Host "  + Created Desktop shortcut: $DesktopLnk" -ForegroundColor Green
}

# 4. Register in Windows Apps & Features (HKCU Uninstall key — no admin required)
$UninstallRegPath = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\QuickSync"
New-Item -Path $UninstallRegPath -Force | Out-Null

$TotalBytes = (Get-ChildItem -Path $InstallRoot -Recurse -File | Measure-Object -Property Length -Sum).Sum
$EstimatedKB = [int][Math]::Ceiling($TotalBytes / 1024)

Set-ItemProperty -Path $UninstallRegPath -Name "DisplayName" -Value $AppName
Set-ItemProperty -Path $UninstallRegPath -Name "DisplayVersion" -Value $AppVersion
Set-ItemProperty -Path $UninstallRegPath -Name "Publisher" -Value $Publisher
Set-ItemProperty -Path $UninstallRegPath -Name "InstallLocation" -Value $InstallRoot
Set-ItemProperty -Path $UninstallRegPath -Name "DisplayIcon" -Value (Join-Path $InstallRoot "icon.ico")
Set-ItemProperty -Path $UninstallRegPath -Name "UninstallString" -Value "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$UninstallScript`""
Set-ItemProperty -Path $UninstallRegPath -Name "QuietUninstallString" -Value "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$UninstallScript`" -Quiet"
Set-ItemProperty -Path $UninstallRegPath -Name "EstimatedSize" -Value $EstimatedKB -Type DWord
Set-ItemProperty -Path $UninstallRegPath -Name "NoModify" -Value 1 -Type DWord
Set-ItemProperty -Path $UninstallRegPath -Name "NoRepair" -Value 1 -Type DWord
Set-ItemProperty -Path $UninstallRegPath -Name "URLInfoAbout" -Value "https://github.com/quietsource/Copy-Sync"

Write-Host "  + Registered in Windows Apps & Features (Publisher: $Publisher)" -ForegroundColor Green
Write-Host ""
Write-Host "Installation complete!" -ForegroundColor Green
Write-Host "  • Launch from Start Menu: $AppName" -ForegroundColor White
Write-Host "  • CLI available in any new terminal: cpc help" -ForegroundColor White
Write-Host "  • Uninstall anytime from Windows Settings > Apps > Installed apps" -ForegroundColor White
