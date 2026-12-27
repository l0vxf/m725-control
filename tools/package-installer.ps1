# Build the Windows installer: dist\setup.exe
#
# setup.exe is a standalone per-user installer built from crates/m725-setup
# with the staged single-file app (dist\m725-gui.exe) embedded at build time.
# It installs to %LOCALAPPDATA%\Programs\M725 Control (no admin prompt),
# creates a Start Menu shortcut and an optional Desktop shortcut, registers a
# standard "Apps & features" uninstall entry, and copies itself into the
# install folder as uninstall.exe. No external installer toolchain is needed:
# only cargo/rustc (the crate uses the already-vendored `windows` crate).
#
# Usage:
#   pwsh tools/package-installer.ps1              # stage app, build setup.exe
#   pwsh tools/package-installer.ps1 -BuildApp    # rebuild the app release first
#   pwsh tools/package-installer.ps1 -AppExe PATH # embed a specific app exe (dev)

param(
    [switch]$BuildApp,
    [string]$AppExe
)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Push-Location $root
try {
    if ($BuildApp) {
        & (Join-Path $PSScriptRoot 'package-release.ps1')
        if ($LASTEXITCODE -ne 0) { throw "package-release.ps1 failed ($LASTEXITCODE)" }
    }

    $stagedApp = Join-Path $root 'dist\m725-gui.exe'
    if (-not (Test-Path -LiteralPath $stagedApp)) {
        & (Join-Path $PSScriptRoot 'package-release.ps1')
        if ($LASTEXITCODE -ne 0) { throw "package-release.ps1 failed ($LASTEXITCODE)" }
    }

    $payload = $stagedApp
    if ($AppExe) { $payload = (Resolve-Path -LiteralPath $AppExe).Path }

    if ($AppExe) { $env:M725_APP_EXE = $payload }
    try {
        cargo build --release -p m725-setup
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
    } finally {
        if ($AppExe) { Remove-Item Env:M725_APP_EXE -ErrorAction SilentlyContinue }
    }

    $built = Join-Path $root 'target\release\m725-setup.exe'
    if (-not (Test-Path -LiteralPath $built)) { throw "Missing $built after cargo build" }
    $out = Join-Path $root 'dist\setup.exe'
    Copy-Item -LiteralPath $built -Destination $out -Force

    $file = Get-Item -LiteralPath $out
    $hash = (Get-FileHash -LiteralPath $out -Algorithm SHA256).Hash.ToLowerInvariant()
    $payloadFile = Get-Item -LiteralPath $payload
    "Installer: $out"
    ('Size: {0:N2} MB ({1} bytes)' -f ($file.Length / 1MB), $file.Length)
    "SHA256: $hash"
    "Version: $($file.VersionInfo.FileVersion) - $($file.VersionInfo.ProductName)"
    "Payload: $($payloadFile.FullName) ($($payloadFile.Length) bytes)"
} finally {
    Pop-Location
}
