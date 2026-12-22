# Compare the Windows 1.1.1 preview with this preview on the same isolated desktop.
$ErrorActionPreference='Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw "Use the Windows typography workflow on a hosted runner" }
New-Item -ItemType Directory -Path perf | Out-Null
function Benchmark($Exe,$Name,$Sample) {
    $argsList = '--bench'
    if ($Sample) { $argsList += " corpus/$Sample.md" }
    $log="perf/$Name.log"
    $p=Start-Process $Exe -ArgumentList $argsList -RedirectStandardOutput $log -Wait -PassThru
    if ($p.ExitCode -ne 0 -or !(Select-String -Path $log -Pattern 'first_ms=' -Quiet)) { throw "Failed $Name" }
}
$exe = @{baseline='./dist/preview/1.1.1/MoRead.exe'; fixed='./kit/MoRead.exe'}
Benchmark $exe.fixed 'first' ''
Benchmark $exe.baseline 'baseline-warmup' ''
./kit/MoRead-Corpus.exe corpus 1 --progressive
if ($LASTEXITCODE) { throw "Failed to generate samples" }
./kit/MoRead-Corpus.exe corpus --verify
if ($LASTEXITCODE) { throw "Failed to verify samples" }
foreach ($i in 1..5) {
    $versions = @('baseline','fixed')
    if ($i % 2 -eq 0) { [array]::Reverse($versions) }
    foreach ($sample in @('small','mixed-01','mixed-256','late-256')) {
        foreach ($v in $versions) { Benchmark $exe[$v] "$v-$sample-$i" $sample }
    }
}
$p=Start-Process $exe.baseline -ArgumentList 'corpus/small.md' -PassThru
try {
    Start-Sleep -Seconds 2
    ./kit/measure.ps1 -ReaderPid $p.Id -Seconds 32 -OutFile perf/baseline-idle.csv -SmallDocument
} finally {
    if (!$p.HasExited) {
        [void]$p.CloseMainWindow()
        if (!$p.WaitForExit(5000)) { $p.Kill() }
    }
    $p.Dispose()
}
