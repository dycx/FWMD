# Run externally in a Windows PowerShell console on the Windows test host.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][int]$ReaderPid,
    [ValidateRange(30,86400)][int]$Seconds = 60,
    [string]$OutFile = "MoRead-$ReaderPid-$(Get-Date -Format yyyyMMdd-HHmmss).csv",
    [switch]$SmallDocument
)
$ErrorActionPreference = 'Stop'
if (Test-Path -LiteralPath $OutFile) { throw 'Output already exists' }
if (-not ('MoReadMetrics' -as [type])) {
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class MoReadMetrics {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left,Top,Right,Bottom; }
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out Rect rect);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
}
'@
}
$start = (Get-Process -Id $ReaderPid).StartTime
$old = [MoReadMetrics]::SetThreadDpiAwarenessContext([IntPtr]::new(-4))
if ($old -eq [IntPtr]::Zero) { throw 'Could not enable physical-pixel sampling' }
try {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    for ($i=0; $i -lt $Seconds; $i++) {
        $proc = Get-Process -Id $ReaderPid
        if ($proc.StartTime -ne $start) { throw 'PID reused' }
        $hwnd = $proc.MainWindowHandle
        $r = New-Object MoReadMetrics+Rect
        if (![MoReadMetrics]::GetClientRect($hwnd,[ref]$r) -or [MoReadMetrics]::IsIconic($hwnd) -or ![MoReadMetrics]::IsWindowVisible($hwnd)) { throw 'Invalid window state' }
        $s = @(Get-CimInstance -ClassName Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$ReaderPid")
        if ($s.Count -ne 1 -or $null -eq $s[0].WorkingSetPrivate -or $null -eq $s[0].PrivateBytes) { throw 'WMI data incomplete' }
        $s=$s[0]
        if ($r.Right -le 0 -or $r.Bottom -le 0 -or $s.WorkingSetPrivate -le 0 -or $s.PrivateBytes -le 0) { throw "No usable WMI sample at $i" }
        $base = $r.Right -eq 1280 -and $r.Bottom -eq 800
        $valid = if (!$SmallDocument) { 'N/A' } elseif ($base) {
            $s.WorkingSetPrivate -lt 25000000 -and $s.PrivateBytes -lt 35000000
        } else { $s.WorkingSetPrivate -le (20000000L+4L*$r.Right*$r.Bottom) }
        [pscustomobject]@{
            TimeUTC = [DateTime]::UtcNow.ToString('o')
            IDProcess = $ReaderPid
            Width = $r.Right
            Height = $r.Bottom
            WorkingSetPrivate = $s.WorkingSetPrivate
            PrivateBytes = $s.PrivateBytes
            WorkingSet = $s.WorkingSet
            InBudget = $valid
        } | Export-Csv -LiteralPath $OutFile -NoTypeInformation -Append -Encoding UTF8
        $delay = 1000*($i+1)-$clock.ElapsedMilliseconds
        if ($delay -gt 0) { Start-Sleep -Milliseconds $delay }
    }
    $rows = Import-Csv -LiteralPath $OutFile
    if ($rows.Count -ne $Seconds -or @($rows | Select-Object Width,Height -Unique).Count -ne 1) {
        throw 'Sample count or window size changed'
    }
    $rows | Measure-Object WorkingSetPrivate,PrivateBytes -Maximum
    if ($SmallDocument -and ($rows | Select-Object -Last 10 | Where-Object InBudget -eq 'False')) {
        throw 'Small document failed the last 10 idle samples'
    }
} finally { [void][MoReadMetrics]::SetThreadDpiAwarenessContext($old) }
