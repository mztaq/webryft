param([int]$WarmupSeconds = 5, [int]$SampleSeconds = 10)
$ErrorActionPreference = 'Stop'
if ($WarmupSeconds -lt 1 -or $SampleSeconds -lt 1 -or $SampleSeconds -gt 30) { throw 'Use positive warmup and a 1–30 second sample.' }
$repo = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $repo 'experimental/rune/target/release/webryft.exe'
$artifacts = Join-Path $repo 'experimental/rune/artifacts'
New-Item -ItemType Directory -Force -Path $artifacts | Out-Null
$clock = [Diagnostics.Stopwatch]::StartNew()
$process = Start-Process -FilePath $exe -ArgumentList '--isolated' -WindowStyle Normal -PassThru
try {
    do {
        Start-Sleep -Milliseconds 10
        $process.Refresh()
        if ($process.HasExited) { throw 'Application exited during launch.' }
        if ($clock.Elapsed.TotalSeconds -gt 60) { throw 'Window creation timed out.' }
    } while ($process.MainWindowHandle -eq 0)
    $windowMilliseconds = $clock.Elapsed.TotalMilliseconds
    Start-Sleep -Seconds $WarmupSeconds
    $process.Refresh()
    $before = $process.TotalProcessorTime.TotalMilliseconds
    $sample = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds $SampleSeconds
    $process.Refresh()
    $cpuMilliseconds = $process.TotalProcessorTime.TotalMilliseconds - $before
    $result = [ordered]@{
        timestamp = [DateTime]::UtcNow.ToString('o')
        os = [Environment]::OSVersion.VersionString
        logicalProcessors = [Environment]::ProcessorCount
        executable = $exe
        build = 'release'
        scene = 'welcome, isolated preferences'
        windowHandleMilliseconds = [Math]::Round($windowMilliseconds, 2)
        startupMetric = 'MainWindowHandle observed; not first paint, not cold-cache startup'
        warmupSeconds = $WarmupSeconds
        idleSampleSeconds = $sample.Elapsed.TotalSeconds
        cpuMilliseconds = $cpuMilliseconds
        percentOfOneLogicalCpu = [Math]::Round(100 * $cpuMilliseconds / $sample.Elapsed.TotalMilliseconds, 3)
        workingSetMiB = [Math]::Round($process.WorkingSet64 / 1MB, 2)
        privateMiB = [Math]::Round($process.PrivateMemorySize64 / 1MB, 2)
        limitations = 'Single local sample. No typing, frame-latency, or cross-editor comparison. Keep pointer away from the application.'
    }
    $json = $result | ConvertTo-Json
    [IO.File]::WriteAllText((Join-Path $artifacts 'performance.json'), $json, (New-Object Text.UTF8Encoding($false)))
    Write-Output $json
} finally {
    if (!$process.HasExited) {
        $process.CloseMainWindow() | Out-Null
        if (!$process.WaitForExit(5000)) { $process.Kill() }
    }
}
