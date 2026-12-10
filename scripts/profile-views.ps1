param([string]$Name='current', [int]$Runs=3, [string]$Site='', [string]$Document='index.html', [ValidateSet('Code','Design','Split','Live')][string]$View='Design', [string]$Executable='', [switch]$ChildPresentation, [switch]$WarmProfile, [switch]$WithoutSyntax, [switch]$WordWrap, [ValidateRange(1,1000)][int]$Samples=40)
$ErrorActionPreference='Stop'
if ($Name -notmatch '^[a-zA-Z0-9_-]+$' -or $Runs -lt 1 -or $Runs -gt 10) { throw 'Use a simple name and 1–10 runs.' }
$repo=Split-Path -Parent $PSScriptRoot
$exe=Join-Path $repo 'experimental/rune/target/release/webryft.exe'
$sitePath=Join-Path $repo 'tests/fixtures/igcse-site'
if ($Site) { $sitePath=(Resolve-Path -LiteralPath $Site).Path }
if ($Executable) { $exe=(Resolve-Path -LiteralPath $Executable).Path }
$output=Join-Path $repo "experimental/rune/artifacts/performance/$Name"
New-Item -ItemType Directory -Force -Path $output | Out-Null
$previousProfile=$env:WEBVIEW2_USER_DATA_FOLDER
$previousCpuFirst=$env:RUNE_CPU_FIRST
$previousStart=$env:WEBRYFT_PROFILE_START_EPOCH_MS
$previousRuneDirs=$env:RUNE_DIRS_ROOT
if (-not ('WebryftProfileWindow' -as [type])) {
Add-Type -TypeDefinition @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class WebryftProfileWindow {
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int c);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int height,uint f);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect r);
 [StructLayout(LayoutKind.Sequential)] public struct Rect {public int Left,Top,Right,Bottom;}
 delegate bool EnumCallback(IntPtr h,IntPtr p);
 [DllImport("user32.dll")] static extern bool EnumWindows(EnumCallback c,IntPtr p);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
 [DllImport("user32.dll")] static extern int GetWindowText(IntPtr h,StringBuilder b,int n);
 public static IntPtr Find(uint process){IntPtr found=IntPtr.Zero;EnumWindows((h,p)=>{uint id;GetWindowThreadProcessId(h,out id);if(id==process&&IsWindowVisible(h)){var t=new StringBuilder(256);GetWindowText(h,t,256);if(t.ToString()=="Webryft"){found=h;return false;}}return true;},IntPtr.Zero);return found;}
}
'@
}
try {
    $env:RUNE_CPU_FIRST='off'
    foreach ($run in 1..$Runs) {
        $env:RUNE_DIRS_ROOT=Join-Path $output ('rune-'+[guid]::NewGuid().ToString('N'))
        $env:WEBVIEW2_USER_DATA_FOLDER=Join-Path $output $(if($WarmProfile){'profile-warm'}else{'profile-'+[guid]::NewGuid().ToString('N')})
        $result=Join-Path $output "run-$run.json"
        if(Test-Path -LiteralPath $result){throw 'Use a new benchmark name; refusing to reuse existing samples'}
        $clock=[Diagnostics.Stopwatch]::StartNew()
        $arguments=@('--isolated','--project',('"'+$sitePath+'"'),'--open',('"'+(Join-Path $sitePath $Document)+'"'),'--view',$View,'--profile-views',('"'+$result+'"'))
        if ($ChildPresentation) {$arguments+='--profile-child-presentation'}
        if ($WithoutSyntax) {$arguments+='--profile-without-syntax'}
        if ($WordWrap) {$arguments+='--profile-word-wrap'}
        $arguments+=@('--profile-samples',[string]$Samples)
        $env:WEBRYFT_PROFILE_START_EPOCH_MS=[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds().ToString([Globalization.CultureInfo]::InvariantCulture)
        $app=Start-Process -FilePath $exe -ArgumentList $arguments -WindowStyle Normal -PassThru -RedirectStandardOutput (Join-Path $output "run-$run.stdout.log") -RedirectStandardError (Join-Path $output "run-$run.stderr.log")
        $null=$app.Handle
        $memory=@(); $windowMs=$null; $presented=$false; $completed=$false; $failureReason=$null
        try {
            do {
                Start-Sleep -Milliseconds 500
                $app.Refresh()
                if ($app.HasExited) { break }
                $nativeWindow=[WebryftProfileWindow]::Find([uint32]$app.Id)
                if ($null -eq $windowMs -and $nativeWindow -ne [IntPtr]::Zero) { $windowMs=$clock.Elapsed.TotalMilliseconds }
                if (!$presented -and $nativeWindow -ne [IntPtr]::Zero) {
                    [WebryftProfileWindow]::ShowWindow($nativeWindow,9) | Out-Null
                    if (![WebryftProfileWindow]::SetWindowPos($nativeWindow,[IntPtr](-1),0,0,1320,850,0x0040)) {throw 'Cannot present benchmark window'}
                    [WebryftProfileWindow]::SetForegroundWindow($nativeWindow) | Out-Null
                    $presented=$true
                }
                if($presented -and !(Test-Path -LiteralPath $result)) {
                    $measuredWindow=$nativeWindow
                    $measuredRect=New-Object WebryftProfileWindow+Rect
                    # Completion writes its result just before closing the HWND.
                    # Recheck after the OS query so normal shutdown is not an interruption.
                    if(($measuredWindow -eq [IntPtr]::Zero -or ![WebryftProfileWindow]::IsWindowVisible($measuredWindow) -or [WebryftProfileWindow]::IsIconic($measuredWindow)) -and !(Test-Path -LiteralPath $result)){throw 'Benchmark interrupted: owned window was hidden or minimized'}
                    if((![WebryftProfileWindow]::GetWindowRect($measuredWindow,[ref]$measuredRect) -or $measuredRect.Right-$measuredRect.Left -ne 1320 -or $measuredRect.Bottom-$measuredRect.Top -ne 850) -and !(Test-Path -LiteralPath $result)){throw 'Benchmark interrupted: window bounds changed'}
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
            if ($data.samples.Count -ne $Samples) { throw 'Incomplete view benchmark samples' }
            $completed=$true
            $binaryHash=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
            $metadata=[ordered]@{name=$Name; run=$run; commit=(& git -C $repo rev-parse HEAD); os=[Environment]::OSVersion.VersionString; logicalProcessors=[Environment]::ProcessorCount; cpu=(Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name); gpu=@(Get-CimInstance Win32_VideoController | Select-Object -ExpandProperty Name); windowHandleObservedMs=$windowMs; elapsedMs=$clock.Elapsed.TotalMilliseconds; memory=$memory; profileReuse=[bool]$WarmProfile; document=$Document; scope='Fresh process, warm OS caches; profile reuse recorded in profileReuse, not a reboot/cold-disk measurement. Process-tree sums can double-count shared resident pages. GPU startup forced for Rune frame telemetry. No security flags changed.'}
            $metadata['binarySha256']=$binaryHash
            $metadata['workingTreeDirty']=[bool](& git -C $repo status --porcelain)
            $metadata['windowVisibilityCheckedDuringSampling']=$true
            $metadata['runeStateIsolated']=$true
            [IO.File]::WriteAllText((Join-Path $output "run-$run.system.json"),($metadata | ConvertTo-Json -Depth 8),(New-Object Text.UTF8Encoding($false)))
            Write-Output "Profiled $Name run $run`: $result"
        } catch {
            $failureReason=$_.Exception.Message
            throw
        } finally {
            if (!$completed) {
                $failure=[ordered]@{name=$Name;run=$run;completed=$false;reason=$failureReason;elapsedMs=$clock.Elapsed.TotalMilliseconds;document=$Document;memory=$memory;scope='Incomplete run retained for diagnosis; do not include in completed-run percentiles.'}
                [IO.File]::WriteAllText((Join-Path $output "run-$run.failure.json"),($failure|ConvertTo-Json -Depth 8),(New-Object Text.UTF8Encoding($false)))
            }
            # This process opens only the generated corpus with isolated state.
            # Failed scripted edits must not leave a competing benchmark alive.
            if (!$app.HasExited -and !$completed) { $app.Kill(); $app.WaitForExit() }
            elseif (!$app.HasExited) { $app.CloseMainWindow() | Out-Null }
        }
    }
} finally { $env:WEBVIEW2_USER_DATA_FOLDER=$previousProfile; $env:RUNE_CPU_FIRST=$previousCpuFirst; $env:WEBRYFT_PROFILE_START_EPOCH_MS=$previousStart; $env:RUNE_DIRS_ROOT=$previousRuneDirs }
