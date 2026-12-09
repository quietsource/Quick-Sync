<#
.SYNOPSIS
    Uninstalls Quick Sync Files and the Quick Sync CLI (cpc) cleanly for the current Windows user.
#>
param(
    [switch]$Quiet
)

$ErrorActionPreference = "SilentlyContinue"

$AppName = "Quick Sync Files"
$InstallRoot = Join-Path $env:LOCALAPPDATA "QuickSync"
$InstallBin = Join-Path $InstallRoot "bin"

if (-not $Quiet) {
    Write-Host "Uninstalling $AppName and Quick Sync CLI (cpc)..." -ForegroundColor Cyan
}

# 1. Stop running Quick Sync Files instances if any
Get-Process -Name "quicksync-files" -ErrorAction SilentlyContinue | Stop-Process -Force

# 2. Revert Windows Default File Manager hook if registered
$FolderHook = "HKCU:\Software\Classes\Folder\shell\open\command"
if (Test-Path $FolderHook) {
    $cmd = (Get-ItemProperty -Path $FolderHook -Name "(default)")."(default)"
    if ($cmd -and $cmd.ToLower().Contains("quicksync-files")) {
        Remove-Item -Path "HKCU:\Software\Classes\Folder\shell\open" -Recurse -Force
        if (-not $Quiet) { Write-Host "  - Restored default Windows Explorer folder handler" -ForegroundColor Yellow }
    }
}

# 3. Remove from User PATH directly via HKCU:\Environment (instant, never hangs)
$EnvRegPath = "HKCU:\Environment"
$UserPath = (Get-ItemProperty -Path $EnvRegPath -Name "Path" -ErrorAction SilentlyContinue).Path
if ($UserPath) {
    $Filtered = ($UserPath.Split(";") | Where-Object { $_ -ne "" -and $_ -ne $InstallBin }) -join ";"
    Set-ItemProperty -Path $EnvRegPath -Name "Path" -Value $Filtered -Type ExpandString
    if (-not $Quiet) { Write-Host "  - Removed $InstallBin from User PATH" -ForegroundColor Yellow }
}

# 4. Remove Start Menu & Desktop shortcuts
$StartLnk = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\$AppName.lnk"
if (Test-Path $StartLnk) { Remove-Item -Force $StartLnk }
$DesktopLnk = Join-Path ([Environment]::GetFolderPath("Desktop")) "$AppName.lnk"
if (Test-Path $DesktopLnk) { Remove-Item -Force $DesktopLnk }

# 5. Remove Windows Apps & Features entry
$UninstallRegPath = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\QuickSync"
if (Test-Path $UninstallRegPath) {
    Remove-Item -Path $UninstallRegPath -Recurse -Force
}

# 6. Remove installed files (schedule self-cleanup if running from inside $InstallRoot)
if (Test-Path $InstallRoot) {
    Start-Process -WindowStyle Hidden -FilePath "cmd.exe" -ArgumentList "/C timeout /t 1 /nobreak >nul & rmdir /s /q `"$InstallRoot`""
}

if (-not $Quiet) {
    Write-Host "$AppName has been uninstalled." -ForegroundColor Green
}
