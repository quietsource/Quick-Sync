<#
.SYNOPSIS
    Builds Quick Sync (cpc CLI + Quick Sync Files desktop app) with all caches in .tools/
    and optionally installs both to %LOCALAPPDATA%\QuickSync\bin and adds cpc to User PATH.
.EXAMPLE
    .\scripts\build.ps1
    .\scripts\build.ps1 -Install
    .\scripts\build.ps1 -CliOnly
#>
param(
    [switch]$Install,
    [switch]$DebugBuild,
    [switch]$CliOnly
)

$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$ToolsDir = Join-Path $RepoRoot ".tools"
$CargoHome = Join-Path $ToolsDir "cargo"
$TargetDir = Join-Path $ToolsDir "target"
$BinDir = Join-Path $ToolsDir "bin"
$AppDir = Join-Path $RepoRoot "apps\quicksync-files"

New-Item -ItemType Directory -Force -Path $CargoHome, $TargetDir, $BinDir | Out-Null

$env:CARGO_HOME = $CargoHome
$env:CARGO_TARGET_DIR = $TargetDir

Push-Location $RepoRoot
try {
    $profileDir = if ($DebugBuild) { "debug" } else { "release" }
    $cargoFlags = if ($DebugBuild) { @() } else { @("--release") }

    # 1. Build Quick Sync CLI (cpc)
    Write-Host "Building Quick Sync CLI (cpc)..." -ForegroundColor Cyan
    if ($DebugBuild) { cargo build -p quicksync-cli } else { cargo build -p quicksync-cli --release }
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Copy-Item -Force (Join-Path $TargetDir "$profileDir\cpc.exe") (Join-Path $BinDir "cpc.exe")
    Write-Host "Staged CLI: $BinDir\cpc.exe" -ForegroundColor Green

    # 2. Build Quick Sync Files desktop app (unless -CliOnly)
    if (-not $CliOnly) {
        Write-Host "Building Quick Sync Files frontend..." -ForegroundColor Cyan
        Push-Location $AppDir
        try {
            if (Get-Command bun -ErrorAction SilentlyContinue) {
                bun run build
            } else {
                npm run build
            }
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        } finally {
            Pop-Location
        }

        Write-Host "Building Quick Sync Files desktop binary..." -ForegroundColor Cyan
        if ($DebugBuild) { cargo build -p quicksync-files } else { cargo build -p quicksync-files --release }
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        Copy-Item -Force (Join-Path $TargetDir "$profileDir\quicksync-files.exe") (Join-Path $BinDir "quicksync-files.exe")
        Write-Host "Staged App: $BinDir\quicksync-files.exe" -ForegroundColor Green
    }

    # 3. Install both binaries and auto-add to User PATH
    if ($Install) {
        $InstallDir = Join-Path $env:LOCALAPPDATA "QuickSync\bin"
        New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
        Copy-Item -Force (Join-Path $BinDir "cpc.exe") (Join-Path $InstallDir "cpc.exe")
        if ((Test-Path (Join-Path $BinDir "quicksync-files.exe")) -and (-not $CliOnly)) {
            Copy-Item -Force (Join-Path $BinDir "quicksync-files.exe") (Join-Path $InstallDir "quicksync-files.exe")
        }

        $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
        if (-not $UserPath) { $UserPath = "" }
        $PathParts = $UserPath.Split(";") | Where-Object { $_ -ne "" }
        if ($PathParts -notcontains $InstallDir) {
            $NewPath = ($PathParts + $InstallDir) -join ";"
            [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
            Write-Host "Installed Quick Sync to $InstallDir and added it to your User PATH." -ForegroundColor Green
            Write-Host "Open a new terminal and run 'cpc help' or 'quicksync-files'." -ForegroundColor Yellow
        } else {
            Write-Host "Updated Quick Sync in $InstallDir (already in User PATH)." -ForegroundColor Green
        }
    }
} finally {
    Pop-Location
}
