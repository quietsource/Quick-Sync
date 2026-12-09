<#
.SYNOPSIS
    Builds Copy Sync (cpc) with all Cargo caches and build artifacts isolated inside .tools/
    and optionally installs cpc to the user PATH.
.EXAMPLE
    .\scripts\build.ps1
    .\scripts\build.ps1 -Install
#>
param(
    [switch]$Install,
    [switch]$DebugBuild
)

$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$ToolsDir = Join-Path $RepoRoot ".tools"
$CargoHome = Join-Path $ToolsDir "cargo"
$TargetDir = Join-Path $ToolsDir "target"
$BinDir = Join-Path $ToolsDir "bin"

New-Item -ItemType Directory -Force -Path $CargoHome, $TargetDir, $BinDir | Out-Null

$env:CARGO_HOME = $CargoHome
$env:CARGO_TARGET_DIR = $TargetDir

Push-Location $RepoRoot
try {
    if ($DebugBuild) {
        Write-Host "Building cpc (debug) with caches in .tools/..." -ForegroundColor Cyan
        cargo build
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        $BuiltExe = Join-Path $TargetDir "debug\cpc.exe"
    } else {
        Write-Host "Building cpc (release) with caches in .tools/..." -ForegroundColor Cyan
        cargo build --release
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        $BuiltExe = Join-Path $TargetDir "release\cpc.exe"
    }

    $DestExe = Join-Path $BinDir "cpc.exe"
    Copy-Item -Force $BuiltExe $DestExe
    Write-Host "Staged binary: $DestExe" -ForegroundColor Green

    if ($Install) {
        $InstallDir = Join-Path $env:LOCALAPPDATA "cpc\bin"
        New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
        Copy-Item -Force $DestExe (Join-Path $InstallDir "cpc.exe")

        $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
        if (-not $UserPath) { $UserPath = "" }
        $PathParts = $UserPath.Split(";") | Where-Object { $_ -ne "" }
        if ($PathParts -notcontains $InstallDir) {
            $NewPath = ($PathParts + $InstallDir) -join ";"
            [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
            Write-Host "Installed cpc to $InstallDir and added it to your User PATH." -ForegroundColor Green
            Write-Host "Open a new terminal and run 'cpc help' to verify." -ForegroundColor Yellow
        } else {
            Write-Host "Updated cpc in $InstallDir (already in User PATH)." -ForegroundColor Green
        }
    }
} finally {
    Pop-Location
}
