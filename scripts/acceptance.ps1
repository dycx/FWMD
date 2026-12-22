# Windows PowerShell 5.1+, from an extracted local directory. No elevation.
[CmdletBinding()]
param([switch]$Full, [switch]$VerifyOnly)
Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
$reader = Join-Path $PSScriptRoot 'MoRead.exe'
$generator = Join-Path $PSScriptRoot 'MoRead-Corpus.exe'
$expected = @('MoRead.exe','MoRead-Corpus.exe','acceptance.ps1','measure.ps1','CHECKS.md','acceptance.md','fonts.md','selection.md','inline-code.md')
$pending = @($expected)
foreach ($line in Get-Content -LiteralPath (Join-Path $PSScriptRoot 'SHA256SUMS.txt')) {
    if ($line -cnotmatch '^([a-f0-9]{64})  ([-a-zA-Z0-9.]+)$') { throw 'Invalid checksum format' }
    $sha = $Matches[1]
    $name = $Matches[2]
    if ($pending -cnotcontains $name) { throw "Unexpected or duplicate file: $name" }
    $pending = @($pending | Where-Object { $_ -cne $name })
    $item = Get-Item -LiteralPath (Join-Path $PSScriptRoot $name)
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Unexpected link: $name" }
    if ((Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256).Hash -ne $sha) {
        throw "Hash mismatch: $name"
    }
    if ($name -like '*.exe') {
        $br = [IO.BinaryReader]::new([IO.File]::OpenRead($item.FullName))
        try {
            if ($br.ReadUInt16() -ne 0x5a4d) { throw "Not MZ: $name" }
            $br.BaseStream.Position = 60
            $pe = $br.ReadUInt32()
            $br.BaseStream.Position = $pe
            if ($br.ReadUInt32() -ne 0x4550 -or $br.ReadUInt16() -ne 0x8664) { throw "Not x64: $name" }
            $br.BaseStream.Position = $pe + 24
            if ($br.ReadUInt16() -ne 0x20b) { throw "Not PE32+: $name" }
            $br.BaseStream.Position = $pe + 24 + 68
            $subsystem = if ($name -eq 'MoRead.exe') { 2 } else { 3 }
            if ($br.ReadUInt16() -ne $subsystem) { throw "Wrong subsystem: $name" }
        } finally { $br.Dispose() }
    }
}
if ($pending.Count) { throw "Missing checksums: $pending" }
$windowsHost = [Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT
if ($windowsHost -and [Diagnostics.FileVersionInfo]::GetVersionInfo($reader).ProductVersion -ne '1.1.2') {
    throw 'Unexpected product version'
}
Write-Host 'MoRead 1.1.2 - SHA-256 and PE checks OK'
if ($VerifyOnly) { return }
if (!$windowsHost -or ![Environment]::Is64BitProcess) { throw 'Use a 64-bit Windows PowerShell console' }
$out = Join-Path $PSScriptRoot ("results-{0}-{1}" -f (Get-Date -Format yyyyMMdd-HHmmss-fff),$PID)
[void](New-Item -ItemType Directory -Path $out)
Write-Host "Results: $out"
$corpus = Join-Path $out 'corpus'
$rounds = if ($Full) { 3 } else { 1 }
$issues = New-Object 'System.Collections.Generic.List[string]'
function Add-Issue([string]$Message) {
    $issues.Add($Message)
    Add-Content -LiteralPath (Join-Path $out 'issues.txt') -Value $Message -Encoding UTF8
    Write-Warning $Message
}
function Read-Value([string]$Log, [string]$Key) {
    $m = [regex]::Match($Log, '(?m)(?:^| )' + [regex]::Escape($Key) + '=([0-9]+(?:\.[0-9]+)?)(?=\s|$)')
    if (!$m.Success) { throw "Missing metric: $Key" }
    return [double]::Parse($m.Groups[1].Value, [cultureinfo]::InvariantCulture)
}
function Invoke-Case([string]$Mode, [string]$Label, [int]$Round, [string[]]$Names) {
    $id = "$Mode-$Label-$Round"
    Write-Host $id
    $prefix = Join-Path $out $id
    $si = [Diagnostics.ProcessStartInfo]::new()
    $si.FileName = $reader
    $si.UseShellExecute = $false
    $si.WorkingDirectory = $corpus
    $si.RedirectStandardOutput = $true
    $si.RedirectStandardError = $true
    $params = @()
    if ($Mode -ne 'idle') { $params += "--$Mode" }
    foreach ($sample in $Names) { $params += ('"' + (Join-Path $corpus "$sample.md") + '"') }
    $si.Arguments = $params -join ' '
    $p = [Diagnostics.Process]::Start($si)
    try {
        $stdout = $p.StandardOutput.ReadToEndAsync()
        $stderr = $p.StandardError.ReadToEndAsync()
        if ($Mode -eq 'idle') {
            for ($i=0; $i -lt 200; $i++) {
                if ($p.HasExited) { throw 'Reader exited before sampling' }
                $p.Refresh()
                if ($p.MainWindowHandle -ne [IntPtr]::Zero) { break }
                Start-Sleep -Milliseconds 100
            }
            $small = $Label -in @('blank','small')
            $csv = "$prefix.csv"
            & (Join-Path $PSScriptRoot 'measure.ps1') -ReaderPid $p.Id -Seconds 32 -OutFile $csv -SmallDocument:$small | Out-Host
            $last = @(Import-Csv -LiteralPath $csv | Select-Object -Last 10)
            [pscustomobject]@{
                Case = $id
                Width = $last[0].Width
                Height = $last[0].Height
                PeakLast10PWS = ($last | Measure-Object WorkingSetPrivate -Maximum).Maximum
                PeakLast10PrivateBytes = ($last | Measure-Object PrivateBytes -Maximum).Maximum
                Gate = if ($small) { 'within limit at observed size' } else { 'manual trend review' }
            } | Export-Csv -LiteralPath (Join-Path $out 'idle.csv') -Append -NoTypeInformation -Encoding UTF8
            if ($last[0].Width -ne '1280' -or $last[0].Height -ne '800') { Add-Issue "$id baseline dimensions not observed" }
            if (!$p.CloseMainWindow() -or !$p.WaitForExit(10000)) { throw 'Reader did not close' }
        } elseif ($Mode -eq 'stress') {
            $clock = [Diagnostics.Stopwatch]::StartNew()
            $observed = 0
            while (!$p.WaitForExit(1000)) {
                if ($clock.ElapsedMilliseconds -gt 600000) { throw 'Reader timed out' }
                $s = @(Get-CimInstance -ClassName Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($p.Id)")
                if ($p.HasExited) { break }
                if ($s.Count -ne 1 -or $s[0].WorkingSetPrivate -le 0 -or $s[0].PrivateBytes -le 0) {
                    throw 'Stress WMI data incomplete'
                }
                $observed++
                [pscustomobject]@{
                    TimeUTC = [DateTime]::UtcNow.ToString('o')
                    IDProcess = $p.Id
                    WorkingSetPrivate = $s[0].WorkingSetPrivate
                    PrivateBytes = $s[0].PrivateBytes
                    WorkingSet = $s[0].WorkingSet
                } | Export-Csv -LiteralPath "$prefix.csv" -Append -NoTypeInformation -Encoding UTF8
            }
            if (!$observed) { Add-Issue "$id ended without a stress WMI sample" }
        } elseif (!$p.WaitForExit(600000)) { throw 'Reader timed out' }
        $log = $stdout.Result
        $log | Set-Content -LiteralPath "$prefix.log" -Encoding UTF8
        $stderr.Result | Set-Content -LiteralPath "$prefix.err" -Encoding UTF8
        if ($p.ExitCode -ne 0) { throw "Reader exit $($p.ExitCode)" }
        if ($Mode -eq 'idle') { return }
        $row = [ordered]@{Case=$id}
        foreach ($key in @('window_us','first_ms','complete_us','tabs','frames','p50_work_us','p95_work_us','p99_work_us','max_us','total_ms','denied','admission_peak','CACHE','PAGES','PAGED_INDEX','media_overruns','media_rejected')) {
            $row[$key] = Read-Value $log $key
        }
        $want = if ($Label -eq 'blank') { 1 } elseif ($Mode -ne 'stress') { 121 } elseif ($Names.Count -eq 1) { 20001 } else { 201 }
        if ($row.frames -ne $want -or $row.tabs -ne $Names.Count) { throw 'Incomplete frames or tabs' }
        [pscustomobject]$row | Export-Csv -LiteralPath (Join-Path $out 'summary.csv') -Append -NoTypeInformation -Encoding UTF8
        if ($row.first_ms -ge 300 -or $row.window_us -ge 100000) { Add-Issue "$id internal startup threshold" }
        if ($row.p95_work_us -gt 16670 -or $row.p99_work_us -gt 33340) { Add-Issue "$id frame work threshold" }
        if ($row.admission_peak -gt 88MB -or $row.CACHE -gt 16MB -or $row.PAGES -gt 4MB -or $row.PAGED_INDEX -ge 1000000 -or $row.media_overruns -gt 0) {
            Add-Issue "$id memory accounting threshold"
        }
    } finally {
        if (!$p.HasExited) {
            [void]$p.CloseMainWindow()
            if (!$p.WaitForExit(5000)) { $p.Kill() }
        }
        $p.Dispose()
    }
}
function Test-Case([string]$Mode,[string]$Label,[int]$Round,[string[]]$Names) {
    try { Invoke-Case $Mode $Label $Round $Names }
    catch { Add-Issue "$Mode-$Label-$Round failed - $_" }
}
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'SHA256SUMS.txt') -Destination $out
[pscustomobject]@{
    OS = (Get-CimInstance Win32_OperatingSystem).Version
    CPU = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name
    RAM = (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
    PowerShell = $PSVersionTable.PSVersion.ToString()
    Full = [bool]$Full
} | Export-Csv -LiteralPath (Join-Path $out 'machine.csv') -NoTypeInformation -Encoding UTF8
if ($Full) { & $generator $corpus 20 --large --progressive } else { & $generator $corpus 1 }
if ($LASTEXITCODE -ne 0) { throw 'Fixture generation failed' }
& $generator $corpus --verify
if ($LASTEXITCODE -ne 0) { throw 'Fixture checks failed' }
$files = @('blank','small','mixed-01')
if ($Full) { $files += @('bytes-256000000','mixed-256','late-256') }
foreach ($i in 1..5) {
    foreach ($label in $files) {
        $samples = @()
        if ($label -ne 'blank') { $samples += $label }
        Test-Case bench $label $i $samples
    }
}
foreach ($i in 1..$rounds) {
    foreach ($label in $files) {
        if ($label -in @('mixed-256','late-256')) { continue }
        $samples = @()
        if ($label -ne 'blank') { $samples += $label }
        Test-Case idle $label $i $samples
    }
    if ($Full) {
        foreach ($n in @(5,10,20)) {
            $samples = @(1..$n | ForEach-Object { 'mixed-{0:d2}' -f $_ })
            Test-Case stress "tabs$n" $i $samples
        }
        Test-Case stress scroll $i @('mixed-01')
    }
}
Write-Host "Results: $out. See CHECKS.md for manual tests."
if ($issues.Count) { throw "$($issues.Count) checks need review. See issues.txt." }
Write-Host 'Automated subset finished. Windows manual acceptance is still required.'
