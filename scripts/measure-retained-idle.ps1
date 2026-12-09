param([int]$SampleSeconds=10)
$ErrorActionPreference='Stop'
if ($SampleSeconds -lt 5 -or $SampleSeconds -gt 30) { throw 'Sample for 5–30 seconds.' }
$repo=Split-Path -Parent $PSScriptRoot
$out=Join-Path $repo 'experimental/rune/artifacts/performance/retained-idle'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$script=Join-Path $out 'input.json'
[IO.File]::WriteAllText($script,'[{"t":12,"type":"click","key":"mode-Code"},{"t":13,"type":"move","x":1,"y":1}]')
$oldProfile=$env:WEBVIEW2_USER_DATA_FOLDER
$oldCpu=$env:RUNE_CPU_FIRST
$env:WEBVIEW2_USER_DATA_FOLDER=Join-Path $out ('profile-'+[guid]::NewGuid().ToString('N'))
$env:RUNE_CPU_FIRST='off'
$exe=Join-Path $repo 'experimental/rune/target/release/webryft.exe'
$site=Join-Path $repo 'tests/fixtures/igcse-site'
$app=$null
function Snapshot([int]$RootId) {
    $all=@(Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId)
    $ids=@($RootId)
    do {
        $children=@($all | Where-Object { $_.ParentProcessId -in $ids -and $_.ProcessId -notin $ids } | Select-Object -ExpandProperty ProcessId)
        $ids+=$children
    } while ($children.Count -gt 0)
    $map=@{}
    foreach($id in $ids) {
        $process=Get-Process -Id $id -ErrorAction SilentlyContinue
        if($process) {$map[[string]$id]=[pscustomobject]@{cpu=$process.TotalProcessorTime.TotalMilliseconds;privateMiB=$process.PrivateMemorySize64/1MB;workingMiB=$process.WorkingSet64/1MB}}
    }
    return $map
}
try {
    $app=Start-Process -FilePath $exe -ArgumentList @('--isolated','--project',('"'+$site+'"'),'--open',('"'+(Join-Path $site 'index.html')+'"'),'--view','Live','--window-script',('"'+$script+'"')) -WindowStyle Normal -PassThru -RedirectStandardOutput (Join-Path $out 'stdout.log') -RedirectStandardError (Join-Path $out 'stderr.log')
    $null=$app.Handle
    # Allow browser startup, both warmed canvases and the final Code view to settle.
    Start-Sleep -Seconds 22
    if($app.HasExited) {throw 'Idle workload exited early.'}
    if(!(Get-Content -Raw (Join-Path $out 'stdout.log')).Contains('rune-script-done')) {throw 'Idle workload replay did not finish.'}
    $before=Snapshot $app.Id
    $clock=[Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds $SampleSeconds
    $after=Snapshot $app.Id
    $elapsed=$clock.Elapsed.TotalMilliseconds
    $cpu=0.0
    foreach($key in $after.Keys) {if($before.ContainsKey($key)) {$cpu+=$after[$key].cpu-$before[$key].cpu}}
    $result=[ordered]@{scenario='Live visited, Code active, two hidden retained controllers, original offline fixture';sampleMs=$elapsed;appCpuMs=$after[[string]$app.Id].cpu-$before[[string]$app.Id].cpu;treeCpuMs=$cpu;treePercentOfOneLogicalCpu=100*$cpu/$elapsed;appPrivateMiB=$after[[string]$app.Id].privateMiB;treePrivateMiB=($after.Values | Measure-Object privateMiB -Sum).Sum;treeWorkingMiB=($after.Values | Measure-Object workingMiB -Sum).Sum;processes=$after.Count;scope='One local sample, no profiler polling timer. Process-tree resident sums can double-count shared pages; not a suspension benchmark.'}
    $json=$result | ConvertTo-Json -Depth 5
    [IO.File]::WriteAllText((Join-Path $out 'result.json'),$json)
    Write-Output $json
} finally {
    if($app -and !$app.HasExited) {$app.CloseMainWindow() | Out-Null;if(!$app.WaitForExit(5000)) {$app.Kill()}}
    $env:WEBVIEW2_USER_DATA_FOLDER=$oldProfile
    $env:RUNE_CPU_FIRST=$oldCpu
}
