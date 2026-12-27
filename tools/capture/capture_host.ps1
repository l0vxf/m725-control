# Elevated capture host for Phase 3.
# Started once via UAC; watches captures\_control\req.txt for START <name> / STOP / EXIT
# and runs USBPcapCMD on the root hub control device for each capture.
# Stop is graceful: USBPcapCMD exits its wait loop when it reads a 'q' key event
# (verified in its disassembly at 0x1003ead); the event is injected into the shared
# console input buffer with WriteConsoleInputW so the pcap is flushed and closed.
# If graceful stop fails, the process is terminated (pcap may then lack buffered data).

param(
    [Parameter(Mandatory = $true)][string]$Root,
    [string]$ControlDevice = '\\.\USBPcap1',
    [switch]$FixUSB
)

$ErrorActionPreference = 'Continue'
$ctrl = Join-Path $Root '_control'
New-Item -ItemType Directory -Force -Path $ctrl | Out-Null
$logFile = Join-Path $ctrl 'host.log'
$statusFile = Join-Path $ctrl 'status.txt'
$reqFile = Join-Path $ctrl 'req.txt'
$usb = 'C:\Program Files\USBPcap\USBPcapCMD.exe'

function Log([string]$m) {
    $ts = Get-Date -Format 'yyyy-MM-dd HH:mm:ss.fff'
    Add-Content -Path $logFile -Value "$ts $m" -Encoding utf8
}
function SetStatus([string]$s) {
    $tmp = "$statusFile.tmp"
    Set-Content -Path $tmp -Value $s -Encoding ascii
    Move-Item -Force $tmp $statusFile
}
function Show-File([string]$p) {
    if (Test-Path $p) { return ((Get-Content -Raw $p -ErrorAction SilentlyContinue) + '').Trim() }
    return ''
}
function Get-CtrlDevs {
    $found = @()
    foreach ($n in 1..12) {
        $dn = "\\.\USBPcap$n"
        try {
            $fs = [IO.File]::Open($dn, 'Open', 'ReadWrite', 'ReadWrite')
            $fs.Close()
            $found += $dn
        } catch { }
    }
    return $found
}

try {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ConsoleInputInjector {
    [StructLayout(LayoutKind.Explicit, CharSet = CharSet.Unicode)]
    public struct INPUT_RECORD {
        [FieldOffset(0)] public ushort EventType;
        [FieldOffset(4)] public uint bKeyDown;
        [FieldOffset(8)] public ushort wRepeatCount;
        [FieldOffset(10)] public ushort wVirtualKeyCode;
        [FieldOffset(12)] public ushort wVirtualScanCode;
        [FieldOffset(14)] public char UnicodeChar;
        [FieldOffset(16)] public uint dwControlKeyState;
    }
    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern IntPtr GetStdHandle(int nStdHandle);
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    private static extern bool WriteConsoleInputW(IntPtr hConsoleInput, INPUT_RECORD[] lpBuffer, uint nLength, out uint lpNumberOfEventsWritten);
    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool FlushConsoleInputBuffer(IntPtr hConsoleInput);
    public static string Flush() {
        IntPtr h = GetStdHandle(-10);
        if (h == IntPtr.Zero || h == new IntPtr(-1)) return "no stdin handle";
        bool ok = FlushConsoleInputBuffer(h);
        return ok ? "ok" : ("FlushConsoleInputBuffer failed err=" + Marshal.GetLastWin32Error());
    }
    public static string SendQ() {
        IntPtr h = GetStdHandle(-10);
        if (h == IntPtr.Zero || h == new IntPtr(-1)) return "no stdin handle";
        INPUT_RECORD[] rec = new INPUT_RECORD[1];
        rec[0].EventType = 1; // KEY_EVENT
        rec[0].bKeyDown = 1;
        rec[0].wRepeatCount = 1;
        rec[0].wVirtualKeyCode = 0x51; // 'Q'
        rec[0].wVirtualScanCode = 0x10;
        rec[0].UnicodeChar = 'q';
        rec[0].dwControlKeyState = 0;
        uint written;
        bool ok = WriteConsoleInputW(h, rec, 1, out written);
        if (!ok) return "WriteConsoleInputW failed err=" + Marshal.GetLastWin32Error();
        return "ok written=" + written;
    }
}
'@
    Log ("console input helper loaded; flush test: " + [ConsoleInputInjector]::Flush())
} catch {
    Log ("Add-Type failed: " + $_.Exception.Message)
}

Log "=== host starting (user=$env:USERNAME) ==="
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
Log "elevated=$isAdmin"
if (-not $isAdmin) {
    Log 'not elevated - abort'
    SetStatus 'ERROR not-elevated'
    exit 1
}

# Make sure the previously installed USBPcap driver is loaded.
$scOut = (& sc.exe start USBPcap 2>&1 | Out-String) -replace '\r?\n', ' | '
Log ("sc start USBPcap -> " + $scOut.Trim())
Start-Sleep -Milliseconds 600

$devs = @(Get-CtrlDevs)
$diag = ''
foreach ($n in 1..2) {
    $dn = "\\.\USBPcap$n"
    try {
        $fs = [IO.File]::Open($dn, 'Open', 'ReadWrite', 'ReadWrite')
        $fs.Close()
    } catch {
        $msg = $_.Exception.Message
        if ($_.Exception.InnerException) { $msg = $_.Exception.InnerException.Message }
        $diag += " | $dn -> $msg"
    }
}
Log ("openable control devices: " + ($devs -join ', ') + " | probe errors:" + $diag)

if (($devs -notcontains $ControlDevice) -and $FixUSB) {
    # USBPcap is an upper filter of the USB root hubs. If it was installed after
    # boot, the root hub stacks must be restarted once so the filter attaches.
    Log 'FixUSB: restarting USB root hub stacks so the USBPcap filter attaches'
    $stopOut = (& sc.exe stop USBPcap 2>&1 | Out-String) -replace '\r?\n', ' | '
    Log ("sc stop USBPcap -> " + $stopOut.Trim())
    Start-Sleep -Milliseconds 500
    $hubs = @(Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue |
        Where-Object { $_.InstanceId -match '^USB\\ROOT_HUB' })
    foreach ($h in $hubs) {
        Log ("restarting root hub: " + $h.InstanceId)
        $po = (& pnputil.exe /restart-device "$($h.InstanceId)" 2>&1 | Out-String) -replace '\r?\n', ' | '
        Log ("pnputil -> " + $po.Trim())
    }
    Start-Sleep -Seconds 5
    $devs = @(Get-CtrlDevs)
    Log ("openable control devices after restart: " + ($devs -join ', '))
}

if ($devs -notcontains $ControlDevice) {
    Log "WARNING: requested device $ControlDevice is not openable via .NET pre-check; USBPcapCMD will be tried anyway"
}

SetStatus 'IDLE'

$script:capProc = $null
$script:capName = $null
$script:capErr = $null

while ($true) {
    if (Test-Path $reqFile) {
        $req = ''
        try { $req = ((Get-Content -Raw $reqFile -ErrorAction Stop) + '').Trim() } catch { }
        Remove-Item -Force $reqFile -ErrorAction SilentlyContinue
        Log "REQ: $req"

        if ($req -match '^START\s+([A-Za-z0-9_.-]+)$') {
            $name = $matches[1]
            if ($script:capProc -and -not $script:capProc.HasExited) {
                Log "reject START $name - already capturing $($script:capName)"
            } else {
                $script:capProc = $null
                $pcap = Join-Path $Root ($name + '.pcap')
                if (Test-Path $pcap) { Remove-Item -Force $pcap -ErrorAction SilentlyContinue }
                $outLog = Join-Path $ctrl ($name + '.stdout.log')
                $errLog = Join-Path $ctrl ($name + '.stderr.log')
                # Quote every argument explicitly: both paths may contain spaces.
                $argString = "-d `"$ControlDevice`" -o `"$pcap`" -A -s 65535 -b 67108864"
                Log ("launch: `"$usb`" " + $argString)
                try { Log ("pre-launch console flush: " + [ConsoleInputInjector]::Flush()) } catch { }
                $script:capName = $name
                $script:capErr = $errLog
                try {
                    $script:capProc = Start-Process -FilePath $usb -ArgumentList $argString -PassThru -NoNewWindow `
                        -RedirectStandardOutput $outLog -RedirectStandardError $errLog
                } catch {
                    Log ("launch failed: " + $_.Exception.Message)
                    SetStatus "ERROR launch-failed $name"
                    continue
                }
                Start-Sleep -Milliseconds 900
                $script:capProc.Refresh()
                if ($script:capProc.HasExited) {
                    $msg = "code=$($script:capProc.ExitCode) out=" + (Show-File $outLog) + " err=" + (Show-File $errLog)
                    Log ("USBPcapCMD exited early: " + $msg)
                    SetStatus "ERROR early-exit $name $msg"
                    $script:capProc = $null
                } else {
                    Log "capturing $name pid=$($script:capProc.Id)"
                    SetStatus "CAPTURING $name pid=$($script:capProc.Id)"
                }
            }
        }
        elseif ($req -eq 'STOP') {
            if ($script:capProc -and -not $script:capProc.HasExited) {
                $name = $script:capName
                $p = $script:capProc
                Log "stopping $name pid=$($p.Id)"
                $qres = 'n/a'
                try { $qres = [ConsoleInputInjector]::SendQ() } catch { $qres = "exception: $($_.Exception.Message)" }
                Log ("inject q -> $qres")
                $exited = $false
                try { $exited = $p.WaitForExit(3000) } catch { }
                if ($exited) {
                    Log ("USBPcapCMD exited gracefully code=" + $p.ExitCode)
                } else {
                    Log 'USBPcapCMD did not exit after q; killing'
                    try { & taskkill.exe /PID $p.Id /T /F 2>&1 | Out-Null } catch { }
                    try { [void]$p.WaitForExit(2000) } catch { }
                }
                Start-Sleep -Milliseconds 150
                try { Log ("post-stop console flush: " + [ConsoleInputInjector]::Flush()) } catch { }
                $pcap = Join-Path $Root ($name + '.pcap')
                $len = -1
                if (Test-Path $pcap) { $len = (Get-Item $pcap).Length }
                $err = Show-File $script:capErr
                $outTxt = Show-File (Join-Path $ctrl ($name + '.stdout.log'))
                Log "stopped $name size=$len out=$outTxt err=$err"
                SetStatus "IDLE stopped=$name size=$len"
            } else {
                Log 'STOP with no capture running'
                SetStatus 'IDLE'
            }
            $script:capProc = $null
            $script:capName = $null
        }
        elseif ($req -eq 'EXIT') {
            if ($script:capProc -and -not $script:capProc.HasExited) {
                try { & taskkill.exe /PID $script:capProc.Id /T /F 2>&1 | Out-Null } catch { }
            }
            Log 'EXIT requested'
            SetStatus 'EXITED'
            break
        }
        else {
            Log "unknown request: $req"
        }
    }

    if ($script:capProc) {
        $script:capProc.Refresh()
        if ($script:capProc.HasExited) {
            $name = $script:capName
            $pcap = Join-Path $Root ($name + '.pcap')
            $len = -1
            if (Test-Path $pcap) { $len = (Get-Item $pcap).Length }
            Log "capture $name exited on its own code=$($script:capProc.ExitCode) size=$len err=" + (Show-File $script:capErr)
            SetStatus "ERROR exited $name code=$($script:capProc.ExitCode) size=$len"
            $script:capProc = $null
            $script:capName = $null
        }
    }
    Start-Sleep -Milliseconds 100
}
