param([string]$Name='current', [string]$Site='', [string]$Document='index.html', [ValidateSet('Code','Design','Split','Live')][string[]]$Modes=@('Code','Design','Split','Live'), [switch]$TraceMotion)
$ErrorActionPreference='Stop'
if ($Name -notmatch '^[a-zA-Z0-9_-]+$') {throw 'Use a simple name.'}
$repo=Split-Path -Parent $PSScriptRoot
$output=Join-Path $repo "experimental/rune/artifacts/idle/$Name"
New-Item -ItemType Directory -Force -Path $output | Out-Null
$exe=Join-Path $repo 'experimental/rune/target/release/webryft.exe'
$sitePath=Join-Path $repo 'tests/fixtures/igcse-site'
if($Site){$sitePath=(Resolve-Path -LiteralPath $Site).Path}
$oldProfile=$env:WEBVIEW2_USER_DATA_FOLDER
if (-not ('WebryftIdleWindow' -as [type])) {
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class WebryftIdleWindow {
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int c);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int height,uint f);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect r);
 [StructLayout(LayoutKind.Sequential)] public struct Rect {public int Left,Top,Right,Bottom;}
}
'@
}
function Members([int]$rootId) {
    $all=@(Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId)
    $ids=@([uint32]$rootId)
    do {$next=@($all|Where-Object {$_.ParentProcessId -in $ids -and $_.ProcessId -notin $ids}|Select-Object -ExpandProperty ProcessId);$ids+=$next}while($next.Count)
    @(Get-Process -Id $ids -ErrorAction SilentlyContinue)
}
try {
    foreach($mode in $Modes) {
        $env:WEBVIEW2_USER_DATA_FOLDER=Join-Path $output ('profile-'+[guid]::NewGuid().ToString('N'))
        $idleArguments=@('--isolated','--project',('"'+$sitePath+'"'),'--open',('"'+(Join-Path $sitePath $Document)+'"'),'--view',$mode)
        if($TraceMotion){$idleArguments+=@('--native','--trace',('"'+(Join-Path $output "$mode.motion.jsonl")+'"'))}
        $app=Start-Process -FilePath $exe -ArgumentList $idleArguments -WindowStyle Normal -PassThru -RedirectStandardError (Join-Path $output "$mode.stderr.log") -RedirectStandardOutput (Join-Path $output "$mode.stdout.log")
        try {
            $startup=[Diagnostics.Stopwatch]::StartNew()
            do {$app.Refresh();if($app.HasExited){throw 'Idle test application exited during startup'};if($app.MainWindowHandle -ne [IntPtr]::Zero){break};Start-Sleep -Milliseconds 100}while($startup.Elapsed.TotalSeconds -lt 30)
            if($app.MainWindowHandle -eq [IntPtr]::Zero){throw 'Idle test window did not appear'}
            [WebryftIdleWindow]::ShowWindow($app.MainWindowHandle,9)|Out-Null
            if(![WebryftIdleWindow]::SetWindowPos($app.MainWindowHandle,[IntPtr](-1),0,0,1320,850,0x0040)){throw 'Cannot present idle test window'}
            [WebryftIdleWindow]::SetForegroundWindow($app.MainWindowHandle)|Out-Null
            Start-Sleep -Seconds 7
            # Rune can restore native placement after the first HWND appears.
            # Refresh after startup and verify the final measured window.
            $app.Refresh()
            if(![WebryftIdleWindow]::SetWindowPos($app.MainWindowHandle,[IntPtr](-1),0,0,1320,850,0x0040)){throw 'Cannot position settled idle window'}
            Start-Sleep -Seconds 3
            $idleRect=New-Object WebryftIdleWindow+Rect
            if(![WebryftIdleWindow]::GetWindowRect($app.MainWindowHandle,[ref]$idleRect) -or $idleRect.Right-$idleRect.Left -ne 1320 -or $idleRect.Bottom-$idleRect.Top -ne 850){throw 'Idle window has unexpected final bounds'}
            $previous=@{}; foreach($p in (Members $app.Id)) {$previous[$p.Id]=$p.TotalProcessorTime.TotalMilliseconds}
            $clock=[Diagnostics.Stopwatch]::StartNew();$last=0.0;$samples=@()
            foreach($sample in 1..4) {
                Start-Sleep -Seconds 3
                $members=@(Members $app.Id);$now=$clock.Elapsed.TotalMilliseconds;$cpu=0.0;$next=@{}
                foreach($p in $members) {$value=$p.TotalProcessorTime.TotalMilliseconds;if($previous.ContainsKey($p.Id)) {$cpu+=[Math]::Max(0,$value-$previous[$p.Id])};$next[$p.Id]=$value}
                $gpu=@();$gpuError=$null
                try {$gpu=@(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -ErrorAction Stop|Where-Object { $match=[regex]::Match($_.Name,'pid_(\d+)_');$match.Success -and [int]$match.Groups[1].Value -in $next.Keys }|Select-Object Name,UtilizationPercentage)}catch{$gpuError=$_.Exception.Message}
                $app.Refresh()
                $samples += [ordered]@{intervalMs=$now-$last;treeCpuMs=$cpu;treeOneCorePercent=100*$cpu/($now-$last);treeMachinePercent=100*$cpu/($now-$last)/[Environment]::ProcessorCount;appPrivateMiB=$app.PrivateMemorySize64/1MB;treePrivateMiB=($members|Measure-Object PrivateMemorySize64 -Sum).Sum/1MB;treeWorkingMiB=($members|Measure-Object WorkingSet64 -Sum).Sum/1MB;gpu=$gpu;gpuError=$gpuError}
                $samples[-1]['windowPresented']=$true
                $previous=$next;$last=$now
            }
            [IO.File]::WriteAllText((Join-Path $output "$mode.json"),([ordered]@{mode=$mode;document=$Document;samples=$samples;scope='Visible native window, seven-second startup settling and three seconds after final verified positioning, no benchmark polling. CPU deltas are per process tree; resident sums double-count shared pages. GPU counters retain per-engine values and may have coarse resolution.'}|ConvertTo-Json -Depth 8))
            Write-Output "Profiled idle $mode"
        }finally{
            $app.Refresh()
            if(!$app.HasExited){if(!$app.CloseMainWindow()){throw "Cannot close owned idle window: $($app.Id)"};if(!$app.WaitForExit(10000)){throw "Owned idle test window did not close: $($app.Id)"}}
        }
    }
}finally{$env:WEBVIEW2_USER_DATA_FOLDER=$oldProfile}
