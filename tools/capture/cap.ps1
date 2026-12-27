# Non-elevated control client for capture_host.ps1 (Phase 3).
# Usage: cap.ps1 start <name> | cap.ps1 stop | cap.ps1 status | cap.ps1 exit
param(
    [Parameter(Position = 0)][string]$Command = 'status',
    [Parameter(Position = 1)][string]$Name,
    [string]$Root
)

$ErrorActionPreference = 'Stop'
if (-not $Root) {
    $ws = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
    $Root = Join-Path $ws 'captures'
}
$ctrl = Join-Path $Root '_control'
$reqFile = Join-Path $ctrl 'req.txt'
$statusFile = Join-Path $ctrl 'status.txt'

function Send-Req([string]$text) {
    $tmp = Join-Path $ctrl ("req.{0}.tmp" -f $PID)
    Set-Content -Path $tmp -Value $text -Encoding ascii
    Move-Item -Force $tmp $reqFile
}
function Get-Status {
    if (Test-Path $statusFile) { return ((Get-Content -Raw $statusFile) + '').Trim() }
    return ''
}
function Wait-Status([scriptblock]$ok, [int]$timeoutMs = 8000) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $timeoutMs) {
        $s = Get-Status
        if (& $ok $s) { return $s }
        Start-Sleep -Milliseconds 100
    }
    return Get-Status
}

if (-not (Test-Path $ctrl)) { throw "capture control dir missing: $ctrl (is the elevated host running?)" }

switch ($Command.ToLowerInvariant()) {
    'status' {
        "status: " + (Get-Status)
    }
    'start' {
        if (-not $Name) { throw 'start needs a capture name' }
        if ($Name -notmatch '^[A-Za-z0-9_.-]+$') { throw 'name may only contain letters, digits, _ . -' }
        $before = Get-Status
        Send-Req "START $Name"
        $s = Wait-Status { param($x) $x -match "^CAPTURING $([regex]::Escape($Name)) " -or $x -match '^ERROR' }
        "status: $s"
        if ($s -notmatch "^CAPTURING $([regex]::Escape($Name)) ") { exit 2 }
    }
    'stop' {
        Send-Req 'STOP'
        $s = Wait-Status { param($x) $x -match '^IDLE stopped=' -or $x -match '^ERROR' }
        "status: $s"
        if ($s -notmatch '^IDLE stopped=') { exit 2 }
    }
    'exit' {
        Send-Req 'EXIT'
        Start-Sleep -Milliseconds 500
        "status: " + (Get-Status)
    }
    default { throw "unknown command '$Command' (use start|stop|status|exit)" }
}
