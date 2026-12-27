# Stage the Windows GUI release as one self-contained executable in dist\.
#
# The binary is a single file by design:
# - statically linked MSVC C runtime (.cargo/config.toml: +crt-static), so it
#   imports only Windows system DLLs and needs no VC++ redistributable;
# - Windows GUI subsystem in release (no console window opens behind the app);
# - embedded app icon and version info (assets/m725.rc -> assets/m725-icon.res,
#   linked by build.rs);
# - all images/fonts/demo data are baked in with include_bytes!/include_str!.
#
# Usage:
#   pwsh tools/package-release.ps1            # build release, then stage
#   pwsh tools/package-release.ps1 -SkipBuild # restage the existing binary

param([switch]$SkipBuild)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Push-Location $root
try {
    if (-not $SkipBuild) {
        cargo build --release -p m725-gui
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
    }

    $src = Join-Path $root 'target\release\m725-gui.exe'
    if (-not (Test-Path -LiteralPath $src)) {
        throw "Missing $src; run without -SkipBuild first."
    }

    $outDir = Join-Path $root 'dist'
    New-Item -ItemType Directory -Path $outDir -Force | Out-Null
    $dst = Join-Path $outDir 'm725-gui.exe'
    Copy-Item -LiteralPath $src -Destination $dst -Force

    $file = Get-Item -LiteralPath $dst
    $hash = (Get-FileHash -LiteralPath $dst -Algorithm SHA256).Hash.ToLowerInvariant()
    "Single-file app: $dst"
    ('Size: {0:N2} MB ({1} bytes)' -f ($file.Length / 1MB), $file.Length)
    "SHA256: $hash"
    "Version: $($file.VersionInfo.FileVersion) - $($file.VersionInfo.ProductName)"
} finally {
    Pop-Location
}
