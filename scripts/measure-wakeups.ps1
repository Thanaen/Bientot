<#
.SYNOPSIS
Counts the wake-ups of bientot.exe at rest on Windows, its flyout closed.

.DESCRIPTION
The counterpart of measure-wakeups.sh. Starts each executable as at sign-in on a throwaway data folder whose
settings choose the built-in source, waits for the tray, then compares each thread's context switches, the
CPU cycles and the memory of the process over a window. A context switch is a wake-up: the thread went to
sleep and something woke it. Several executables alternate, so that they share the same conditions. Only the
processes started here are stopped.

.PARAMETER OpenFlyout
Starts with the flyout open instead (--open-flyout).
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string[]] $ExecutablePath,
    [ValidateRange(1, 100)] [int] $Runs = 3,
    [ValidateRange(0, 300)] [int] $SettleSeconds = 10,
    [ValidateRange(5, 3600)] [int] $Seconds = 30,
    [switch] $OpenFlyout
)

$ErrorActionPreference = 'Stop'
Add-Type -Namespace Bientot -Name Native -MemberDefinition @'
[DllImport("kernel32.dll")] public static extern bool QueryProcessCycleTime(IntPtr process, out ulong cycles);
[DllImport("kernel32.dll")] public static extern IntPtr OpenThread(uint access, bool inherit, uint id);
[DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr handle);
[DllImport("kernel32.dll", CharSet = CharSet.Unicode)] public static extern int GetThreadDescription(IntPtr thread, out IntPtr name);
public static string Name(uint id) {
    IntPtr thread = OpenThread(0x0800, false, id), name;
    if (thread == IntPtr.Zero) return "";
    try { return GetThreadDescription(thread, out name) >= 0 ? Marshal.PtrToStringUni(name) : ""; }
    finally { CloseHandle(thread); }
}
'@

function Read-Counts([Diagnostics.Process] $Process) {
    $cycles = [uint64] 0
    $null = [Bientot.Native]::QueryProcessCycleTime($Process.Handle, [ref] $cycles)
    $threads = @{}
    Get-CimInstance Win32_PerfRawData_PerfProc_Thread -Filter "IDProcess=$($Process.Id)" |
        ForEach-Object { $threads[[uint32] $_.IDThread] = [uint32] $_.ContextSwitchesPersec }
    [pscustomobject]@{ At = [Diagnostics.Stopwatch]::GetTimestamp(); Cycles = $cycles; Threads = $threads }
}

$results = foreach ($run in 1..$Runs) {
    foreach ($path in $ExecutablePath) {
        $folder = Join-Path ([IO.Path]::GetTempPath()) "BientotWakeups-$([guid]::NewGuid().ToString('N'))"
        $null = New-Item -ItemType Directory $folder
        '{"schemaVersion":1,"activitySource":"built-in"}' | Set-Content (Join-Path $folder 'settings.json') -Encoding ascii
        $ready = Join-Path $folder 'ready'
        $env:BIENTOT_READY_FILE = $ready
        $arguments = @('--worktime-windows-startup', '--data-dir', "`"$folder`"")
        if ($OpenFlyout) { $arguments += '--open-flyout' }
        $process = Start-Process -FilePath (Resolve-Path -LiteralPath $path).Path -ArgumentList $arguments -PassThru
        try {
            $clock = [Diagnostics.Stopwatch]::StartNew()
            while (-not (Test-Path -LiteralPath $ready)) {
                if ($process.HasExited -or $clock.Elapsed.TotalSeconds -gt 30) { throw "No tray: $path" }
                Start-Sleep -Milliseconds 5
            }
            $readyMs = ((Get-Item -LiteralPath $ready).CreationTimeUtc - $process.StartTime.ToUniversalTime()).TotalMilliseconds
            Start-Sleep -Seconds $SettleSeconds
            $before = Read-Counts $process
            Start-Sleep -Seconds $Seconds
            $after = Read-Counts $process
            if ($process.HasExited) { throw "Exited during the window: $path" }
            $elapsed = ($after.At - $before.At) / [Diagnostics.Stopwatch]::Frequency
            $process.Refresh()
            $threads = $after.Threads.Keys | ForEach-Object {
                [pscustomobject]@{ Name = [Bientot.Native]::Name($_); PerSecond = ($after.Threads[$_] - [uint32] $before.Threads[$_]) / $elapsed }
            } | Sort-Object PerSecond -Descending
            [pscustomobject]@{
                Executable = $path
                WakeUpsPerSecond = [math]::Round(($threads.PerSecond | Measure-Object -Sum).Sum, 2)
                MegacyclesPerSecond = [math]::Round(($after.Cycles - $before.Cycles) / 1e6 / $elapsed, 3)
                PrivateMiB = [math]::Round($process.PrivateMemorySize64 / 1MB, 1)
                WorkingSetMiB = [math]::Round($process.WorkingSet64 / 1MB, 1)
                Handles = $process.HandleCount
                Threads = $threads.Count
                ReadyMs = [math]::Round($readyMs)
                Busiest = ($threads | Select-Object -First 4 | ForEach-Object { '{0} {1:N2}' -f ($_.Name ? $_.Name : '(unnamed)'), $_.PerSecond }) -join ', '
            }
        }
        finally {
            $env:BIENTOT_READY_FILE = $null
            if (-not $process.HasExited) { Stop-Process -Id $process.Id -Force; $process.WaitForExit() }
            Remove-Item -LiteralPath $folder -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}
$results | Format-List
$results | Group-Object Executable | ForEach-Object {
    $sorted = @($_.Group.WakeUpsPerSecond | Sort-Object)
    '{0}: median {1} wake-ups per second ({2} to {3})' -f $_.Name, $sorted[[math]::Floor($sorted.Count / 2)], $sorted[0], $sorted[-1]
}
