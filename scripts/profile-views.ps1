param([string]$Name='current', [int]$Runs=3)
$ErrorActionPreference='Stop'
if ($Name -notmatch '^[a-zA-Z0-9_-]+$' -or $Runs -lt 1 -or $Runs -gt 10) { throw 'Use a simple name and 1–10 runs.' }
$repo=Split-Path -Parent $PSScriptRoot
$exe=Join-Path $repo 'experimental/rune/target/release/webryft.exe'
$site=Join-Path $repo 'tests/fixtures/igcse-site'
$output=Join-Path $repo "experimental/rune/artifacts/performance/$Name"
New-Item -ItemType Directory -Force -Path $output | Out-Null
$previousProfile=$env:WEBVIEW2_USER_DATA_FOLDER
$previousCpuFirst=$env:RUNE_CPU_FIRST
if (-not ('WebryftProfileWindow' -as [type])) {
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class WebryftProfileWindow {
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int c);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int height,uint f);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
}
'@
}
try {
    $env:RUNE_CPU_FIRST='off'
    foreach ($run in 1..$Runs) {
        $env:WEBVIEW2_USER_DATA_FOLDER=Join-Path $output ('profile-'+[guid]::NewGuid().ToString('N'))
        $result=Join-Path $output "run-$run.json"
        $clock=[Diagnostics.Stopwatch]::StartNew()
        $app=Start-Process -FilePath $exe -ArgumentList @('--isolated','--project',('"'+$site+'"'),'--open',('"'+(Join-Path $site 'index.html')+'"'),'--view','Design','--profile-views',('"'+$result+'"')) -WindowStyle Normal -PassThru -RedirectStandardOutput (Join-Path $output "run-$run.stdout.log") -RedirectStandardError (Join-Path $output "run-$run.stderr.log")
        $null=$app.Handle
        $memory=@(); $windowMs=$null; $presented=$false
        try {
            do {
                Start-Sleep -Milliseconds 500
                $app.Refresh()
                if ($app.HasExited) { break }
                if ($null -eq $windowMs -and $app.MainWindowHandle -ne [IntPtr]::Zero) { $windowMs=$clock.Elapsed.TotalMilliseconds }
                if (!$presented -and $app.MainWindowHandle -ne [IntPtr]::Zero) {
                    [WebryftProfileWindow]::ShowWindow($app.MainWindowHandle,9) | Out-Null
                    if (![WebryftProfileWindow]::SetWindowPos($app.MainWindowHandle,[IntPtr](-1),0,0,1320,850,0x0040)) {throw 'Cannot present benchmark window'}
                    [WebryftProfileWindow]::SetForegroundWindow($app.MainWindowHandle) | Out-Null
                    $presented=$true
                }
                $processes=@(Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId)
                $ids=@([uint32]$app.Id)
                do {
                    $children=@($processes | Where-Object { $_.ParentProcessId -in $ids -and $_.ProcessId -notin $ids } | Select-Object -ExpandProperty ProcessId)
                    $ids += $children
                } while ($children.Count -gt 0)
                $members=@(Get-Process -Id $ids -ErrorAction SilentlyContinue)
                $memory += [ordered]@{atMs=$clock.Elapsed.TotalMilliseconds; appWorkingMiB=$app.WorkingSet64/1MB; appPrivateMiB=$app.PrivateMemorySize64/1MB; treeWorkingMiB=($members | Measure-Object WorkingSet64 -Sum).Sum/1MB; treePrivateMiB=($members | Measure-Object PrivateMemorySize64 -Sum).Sum/1MB; processes=$members.Count}
            } while ($clock.Elapsed.TotalSeconds -lt 130)
            if (!$app.HasExited) { $app.Kill(); throw 'View benchmark timed out' }
            $app.WaitForExit()
            if ($app.ExitCode -ne 0 -or !(Test-Path -LiteralPath $result)) { throw "View benchmark failed (PID $($app.Id), exit $($app.ExitCode)); see $output" }
            $data=Get-Content -Raw -LiteralPath $result | ConvertFrom-Json
            if ($data.samples.Count -ne 40) { throw 'Incomplete view benchmark samples' }
            $metadata=[ordered]@{name=$Name; run=$run; commit=(& git -C $repo rev-parse HEAD); os=[Environment]::OSVersion.VersionString; logicalProcessors=[Environment]::ProcessorCount; cpu=(Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name); gpu=@(Get-CimInstance Win32_VideoController | Select-Object -ExpandProperty Name); windowHandleObservedMs=$windowMs; elapsedMs=$clock.Elapsed.TotalMilliseconds; memory=$memory; scope='Fresh WebView2 profile each run; warm OS caches, not a reboot/cold-disk measurement. Process-tree sums can double-count shared resident pages. GPU startup forced for Rune frame telemetry. No security flags changed.'}
            [IO.File]::WriteAllText((Join-Path $output "run-$run.system.json"),($metadata | ConvertTo-Json -Depth 8),(New-Object Text.UTF8Encoding($false)))
            Write-Output "Profiled $Name run $run`: $result"
        } finally { if (!$app.HasExited) { $app.CloseMainWindow() | Out-Null } }
    }
} finally { $env:WEBVIEW2_USER_DATA_FOLDER=$previousProfile; $env:RUNE_CPU_FIRST=$previousCpuFirst }
