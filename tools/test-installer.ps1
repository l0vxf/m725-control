# End-to-end test of dist\setup.exe in silent mode using the installer's test
# hooks, so the real Start Menu, Desktop and "Apps & features" registry are
# never touched. Uses a temporary folder under %TEMP% and removes it at the
# end. No hardware is accessed (the installed app is only run in demo mode).
#
# Usage: pwsh tools\test-installer.ps1 [-Setup PATH] [-AppExe PATH]

param(
    [string]$Setup,
    [string]$AppExe
)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not $Setup) { $Setup = Join-Path $root 'dist\setup.exe' }
if (-not $AppExe) { $AppExe = Join-Path $root 'dist\m725-gui.exe' }
$Setup = (Resolve-Path -LiteralPath $Setup).Path
$AppExe = (Resolve-Path -LiteralPath $AppExe).Path

$work = Join-Path ([System.IO.Path]::GetTempPath()) ("m725-installer-test-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Path $work -Force | Out-Null

$subkey = 'Software\M725ControlSetupTest\Uninstall'
$regPath = "HKCU:\$subkey"
$env:M725_SETUP_UNINSTALL_SUBKEY = $subkey
$env:M725_SETUP_START_MENU = Join-Path $work 'StartMenu'
$env:M725_SETUP_DESKTOP = Join-Path $work 'Desktop'
$startLnk = Join-Path $env:M725_SETUP_START_MENU 'M725 Control.lnk'
$desktopLnk = Join-Path $env:M725_SETUP_DESKTOP 'M725 Control.lnk'
$shell = New-Object -ComObject WScript.Shell
$failures = New-Object System.Collections.Generic.List[string]
$script:checks = 0

function Check([bool]$Condition, [string]$Message) {
    $script:checks++
    if ($Condition) { "  ok   $Message" }
    else { $failures.Add($Message); "  FAIL $Message" }
}

function Invoke-Wait([string]$Exe, [string[]]$Arguments, [string]$Log) {
    Remove-Item -LiteralPath $Log -ErrorAction SilentlyContinue
    $argList = @($Arguments) + @('--log', "`"$Log`"")
    $p = Start-Process -FilePath $Exe -ArgumentList $argList -PassThru
    if (-not $p.WaitForExit(30000)) {
        try { $p.Kill() } catch {}
        throw "timeout waiting for $Exe"
    }
    if (-not (Test-Path -LiteralPath $Log)) { throw "missing log $Log" }
    $lines = Get-Content -LiteralPath $Log
    if ($p.ExitCode -eq 0) { Check ($lines -contains 'result: ok') "log reports result: ok ($([System.IO.Path]::GetFileName($Log)))" }
    return [pscustomobject]@{ ExitCode = $p.ExitCode; Lines = $lines }
}

function Wait-Until([scriptblock]$Condition, [int]$Seconds = 8) {
    $deadline = (Get-Date).AddSeconds($Seconds)
    do {
        if (& $Condition) { return $true }
        Start-Sleep -Milliseconds 200
    } while ((Get-Date) -lt $deadline)
    return [bool](& $Condition)
}

function Test-Shortcut([string]$Lnk, [string]$ExpectedTarget) {
    if (-not (Test-Path -LiteralPath $Lnk)) { return $false }
    $s = $shell.CreateShortcut($Lnk)
    return ($s.TargetPath -eq $ExpectedTarget) -and
           ($s.WorkingDirectory -eq (Split-Path -Parent $ExpectedTarget)) -and
           ($s.Description -eq 'M725 Control') -and
           ($s.IconLocation -like "$ExpectedTarget,*")
}

try {
    "== Silent install (Start Menu + Desktop shortcuts) =="
    $installDir = Join-Path $work 'Installed'
    $res = Invoke-Wait $Setup @('--silent', '--dir', "`"$installDir`"") (Join-Path $work 'install.log')
    Check ($res.ExitCode -eq 0) "setup.exe exits 0 (got $($res.ExitCode))"
    $installedApp = Join-Path $installDir 'm725-gui.exe'
    $installedUninstaller = Join-Path $installDir 'uninstall.exe'
    Check (Test-Path -LiteralPath $installedApp) 'installed m725-gui.exe exists'
    Check (Test-Path -LiteralPath $installedUninstaller) 'installed uninstall.exe exists'
    Check ((Get-FileHash -LiteralPath $installedApp).Hash -eq (Get-FileHash -LiteralPath $AppExe).Hash) 'installed app matches dist\m725-gui.exe'
    Check ((Get-FileHash -LiteralPath $installedUninstaller).Hash -eq (Get-FileHash -LiteralPath $Setup).Hash) 'uninstaller is a copy of setup.exe'
    Check (Test-Shortcut $startLnk $installedApp) 'Start Menu shortcut points at the installed app'
    Check (Test-Shortcut $desktopLnk $installedApp) 'Desktop shortcut points at the installed app'

    Check (Test-Path -LiteralPath $regPath) 'HKCU uninstall entry exists'
    $entry = Get-ItemProperty -LiteralPath $regPath
    Check ($entry.DisplayName -eq 'M725 Control') "DisplayName = M725 Control ($($entry.DisplayName))"
    Check ($entry.DisplayVersion -eq '0.1.0') "DisplayVersion = 0.1.0 ($($entry.DisplayVersion))"
    Check ($entry.Publisher -eq 'mayzen') "Publisher = mayzen ($($entry.Publisher))"
    Check ($entry.DisplayIcon -eq $installedApp) 'DisplayIcon points at the installed app'
    Check ($entry.InstallLocation -eq "$installDir\") "InstallLocation = $installDir\"
    Check ($entry.UninstallString -eq "`"$installedUninstaller`" --uninstall") "UninstallString ($($entry.UninstallString))"
    Check ($entry.QuietUninstallString -eq "`"$installedUninstaller`" --uninstall --silent") "QuietUninstallString ($($entry.QuietUninstallString))"
    Check ($entry.NoModify -eq 1 -and $entry.NoRepair -eq 1) 'NoModify = 1, NoRepair = 1'
    Check ($entry.EstimatedSize -gt 0) "EstimatedSize > 0 ($($entry.EstimatedSize) KB)"
    Check ($entry.InstallDate -match '^20\d{6}$') "InstallDate $($entry.InstallDate)"

    "== Installed app smoke test (demo mode, no hardware) =="
    $shot = Join-Path $work 'installed-app.png'
    $env:M725_GUI_DEMO = '1'
    $env:M725_GUI_DATA_DIR = Join-Path $work 'appdata'
    $env:M725_GUI_SCENARIO = 'overview-macro'
    $env:M725_GUI_THEME = 'light'
    $env:M725_GUI_SCREENSHOT = $shot
    try {
        $app = Start-Process -FilePath $installedApp -PassThru
        Check ($app.WaitForExit(60000)) 'installed app exited'
        Check ($app.ExitCode -eq 0) "installed app exit code 0 (got $($app.ExitCode))"
        Check (Test-Path -LiteralPath $shot) 'installed app wrote a demo screenshot'
    } finally {
        Remove-Item Env:M725_GUI_DEMO, Env:M725_GUI_DATA_DIR, Env:M725_GUI_SCENARIO, Env:M725_GUI_THEME, Env:M725_GUI_SCREENSHOT -ErrorAction SilentlyContinue
    }

    "== Silent uninstall =="
    $res = Invoke-Wait $installedUninstaller @('--uninstall', '--silent') (Join-Path $work 'uninstall.log')
    Check ($res.ExitCode -eq 0) "uninstall.exe exits 0 (got $($res.ExitCode))"
    Check (Wait-Until { -not (Test-Path -LiteralPath $installDir) }) 'install folder removed'
    Check (-not (Test-Path -LiteralPath $startLnk)) 'Start Menu shortcut removed'
    Check (-not (Test-Path -LiteralPath $desktopLnk)) 'Desktop shortcut removed'
    Check (-not (Test-Path -LiteralPath $regPath)) 'HKCU uninstall entry removed'
    $tmpPrefix = '.m725-uninstall-'
    Check (Wait-Until { -not (Get-ChildItem -LiteralPath $work -Force -Filter "$tmpPrefix*.tmp" -ErrorAction SilentlyContinue) }) 'self-delete temp file cleaned up'

    "== Silent install without shortcuts (--no-desktop --no-start-menu) =="
    $installDir2 = Join-Path $work 'Installed2'
    $res = Invoke-Wait $Setup @('--silent', '--no-desktop', '--no-start-menu', '--dir', "`"$installDir2`"", '--no-launch') (Join-Path $work 'install2.log')
    Check ($res.ExitCode -eq 0) "second setup.exe exits 0 (got $($res.ExitCode))"
    Check (Test-Path -LiteralPath (Join-Path $installDir2 'm725-gui.exe')) 'second install has m725-gui.exe'
    Check (-not (Test-Path -LiteralPath $startLnk)) 'no Start Menu shortcut created'
    Check (-not (Test-Path -LiteralPath $desktopLnk)) 'no Desktop shortcut created'
    Check (Test-Path -LiteralPath $regPath) 'uninstall entry exists for second install'
    $res = Invoke-Wait (Join-Path $installDir2 'uninstall.exe') @('--uninstall', '--silent') (Join-Path $work 'uninstall2.log')
    Check ($res.ExitCode -eq 0) "second uninstall.exe exits 0 (got $($res.ExitCode))"
    Check (Wait-Until { -not (Test-Path -LiteralPath $installDir2) }) 'second install folder removed'
    Check (-not (Test-Path -LiteralPath $regPath)) 'uninstall entry removed again'
    Check (Wait-Until { -not (Get-ChildItem -LiteralPath $work -Force -Filter "$tmpPrefix*.tmp" -ErrorAction SilentlyContinue) }) 'second self-delete temp file cleaned up'
} finally {
    Remove-Item Env:M725_SETUP_UNINSTALL_SUBKEY, Env:M725_SETUP_START_MENU, Env:M725_SETUP_DESKTOP -ErrorAction SilentlyContinue
    foreach ($envName in 'M725_GUI_DEMO','M725_GUI_DATA_DIR','M725_GUI_SCENARIO','M725_GUI_THEME','M725_GUI_SCREENSHOT') {
        Remove-Item "Env:$envName" -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath $regPath) { Remove-Item -LiteralPath $regPath -Recurse -Force -ErrorAction SilentlyContinue }
    if (Test-Path -LiteralPath 'HKCU:\Software\M725ControlSetupTest') { Remove-Item -LiteralPath 'HKCU:\Software\M725ControlSetupTest' -Recurse -Force -ErrorAction SilentlyContinue }
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}

""
if ($failures.Count -gt 0) {
    "FAILED: $($failures.Count) of $($script:checks) checks failed:"
    $failures | ForEach-Object { "  - $_" }
    exit 1
}
"PASSED: all $($script:checks) checks"
