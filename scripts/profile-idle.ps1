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
$oldRuneDirs=$env:RUNE_DIRS_ROOT
if (-not ('WebryftIdleWindow' -as [type])) {
Add-Type -TypeDefinition @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class WebryftIdleWindow {
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int c);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int height,uint f);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect r);
 [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll",SetLastError=true)] public static extern IntPtr SendMessageTimeout(IntPtr h,uint m,IntPtr w,IntPtr l,uint flags,uint timeout,out IntPtr result);
 [StructLayout(LayoutKind.Sequential)] public struct Rect {public int Left,Top,Right,Bottom;}
 delegate bool EnumCallback(IntPtr h,IntPtr p);
 [DllImport("user32.dll")] static extern bool EnumWindows(EnumCallback c,IntPtr p);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
 [DllImport("user32.dll")] static extern int GetWindowText(IntPtr h,StringBuilder b,int n);
 public static IntPtr Find(uint process){IntPtr found=IntPtr.Zero;EnumWindows((h,p)=>{uint id;GetWindowThreadProcessId(h,out id);if(id==process&&IsWindowVisible(h)){var t=new StringBuilder(256);GetWindowText(h,t,256);if(t.ToString()=="Webryft"){found=h;return false;}}return true;},IntPtr.Zero);return found;}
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
        if(Test-Path -LiteralPath (Join-Path $output "$mode.json")){throw 'Use a new idle measurement name; refusing to overwrite samples'}
        $env:WEBVIEW2_USER_DATA_FOLDER=Join-Path $output ('profile-'+[guid]::NewGuid().ToString('N'))
        $env:RUNE_DIRS_ROOT=Join-Path $output ('rune-'+[guid]::NewGuid().ToString('N'))
        $idleArguments=@('--isolated','--project',('"'+$sitePath+'"'),'--open',('"'+(Join-Path $sitePath $Document)+'"'),'--view',$mode)
        if($TraceMotion){$idleArguments+=@('--native','--trace',('"'+(Join-Path $output "$mode.motion.jsonl")+'"'))}
        $app=Start-Process -FilePath $exe -ArgumentList $idleArguments -WindowStyle Normal -PassThru -RedirectStandardError (Join-Path $output "$mode.stderr.log") -RedirectStandardOutput (Join-Path $output "$mode.stdout.log")
        $null=$app.Handle
        try {
            $startup=[Diagnostics.Stopwatch]::StartNew()
            do {$app.Refresh();if($app.HasExited){throw 'Idle test application exited during startup'};$idleWindow=[WebryftIdleWindow]::Find([uint32]$app.Id);if($idleWindow -ne [IntPtr]::Zero){break};Start-Sleep -Milliseconds 100}while($startup.Elapsed.TotalSeconds -lt 30)
            if($idleWindow -eq [IntPtr]::Zero){throw 'Idle test window did not appear'}
            [WebryftIdleWindow]::ShowWindow($idleWindow,9)|Out-Null
            if(![WebryftIdleWindow]::SetWindowPos($idleWindow,[IntPtr](-1),0,0,1320,850,0x0040)){throw 'Cannot present idle test window'}
            [WebryftIdleWindow]::SetForegroundWindow($idleWindow)|Out-Null
            Start-Sleep -Seconds 7
            # Rune can restore native placement after the first HWND appears.
            # Refresh after startup and verify the final measured window.
            $app.Refresh()
            $idleWindow=[WebryftIdleWindow]::Find([uint32]$app.Id)
            if(![WebryftIdleWindow]::SetWindowPos($idleWindow,[IntPtr](-1),0,0,1320,850,0x0040)){throw 'Cannot position settled idle window'}
            Start-Sleep -Seconds 3
            $idleRect=New-Object WebryftIdleWindow+Rect
            if(![WebryftIdleWindow]::GetWindowRect($idleWindow,[ref]$idleRect) -or $idleRect.Right-$idleRect.Left -ne 1320 -or $idleRect.Bottom-$idleRect.Top -ne 850){throw 'Idle window has unexpected final bounds'}
            $previous=@{}; foreach($p in (Members $app.Id)) {$previous[$p.Id]=$p.TotalProcessorTime.TotalMilliseconds}
            $clock=[Diagnostics.Stopwatch]::StartNew();$last=0.0;$samples=@()
            foreach($sample in 1..4) {
                Start-Sleep -Seconds 3
                $app.Refresh()
                $sampleWindow=[WebryftIdleWindow]::Find([uint32]$app.Id)
                $sampleVisible=$sampleWindow -ne [IntPtr]::Zero -and [WebryftIdleWindow]::IsWindowVisible($sampleWindow) -and ![WebryftIdleWindow]::IsIconic($sampleWindow)
                if(!$sampleVisible){throw 'Idle measurement interrupted: owned window was hidden or minimized'}
                if(![WebryftIdleWindow]::GetWindowRect($sampleWindow,[ref]$idleRect) -or $idleRect.Right-$idleRect.Left -ne 1320 -or $idleRect.Bottom-$idleRect.Top -ne 850){throw 'Idle measurement interrupted: window bounds changed'}
                $members=@(Members $app.Id);$now=$clock.Elapsed.TotalMilliseconds;$cpu=0.0;$next=@{}
                foreach($p in $members) {$value=$p.TotalProcessorTime.TotalMilliseconds;if($previous.ContainsKey($p.Id)) {$cpu+=[Math]::Max(0,$value-$previous[$p.Id])};$next[$p.Id]=$value}
                $gpu=@();$gpuError=$null
                try {$gpu=@(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -ErrorAction Stop|Where-Object { $match=[regex]::Match($_.Name,'pid_(\d+)_');$match.Success -and [int]$match.Groups[1].Value -in $next.Keys }|Select-Object Name,UtilizationPercentage)}catch{$gpuError=$_.Exception.Message}
                $app.Refresh()
                $samples += [ordered]@{intervalMs=$now-$last;treeCpuMs=$cpu;treeOneCorePercent=100*$cpu/($now-$last);treeMachinePercent=100*$cpu/($now-$last)/[Environment]::ProcessorCount;appPrivateMiB=$app.PrivateMemorySize64/1MB;treePrivateMiB=($members|Measure-Object PrivateMemorySize64 -Sum).Sum/1MB;treeWorkingMiB=($members|Measure-Object WorkingSet64 -Sum).Sum/1MB;gpu=$gpu;gpuError=$gpuError}
                $samples[-1]['windowPresented']=$sampleVisible
                $previous=$next;$last=$now
            }
            [IO.File]::WriteAllText((Join-Path $output "$mode.json"),([ordered]@{mode=$mode;document=$Document;runeStateIsolated=$true;samples=$samples;scope='Visible native window, seven-second startup settling and three seconds after final verified positioning, no benchmark polling. CPU deltas are per process tree; resident sums double-count shared pages. GPU counters retain per-engine values and may have coarse resolution.'}|ConvertTo-Json -Depth 8))
            Write-Output "Profiled idle $mode"
        }catch{
            [IO.File]::WriteAllText((Join-Path $output "$mode.failure.json"),([ordered]@{mode=$mode;document=$Document;completed=$false;reason=$_.Exception.Message}|ConvertTo-Json))
            throw
        }finally{
            if(!$app.HasExited){
                $closeOwned=Get-Process -Id $app.Id -ErrorAction Stop
                if($closeOwned.StartTime -ne $app.StartTime){throw 'Owned process identity changed before close'}
                $closeOwned.Refresh()
                $null=$closeOwned.Handle
                $closeWindow=[WebryftIdleWindow]::Find([uint32]$app.Id)
                $closeResult=[IntPtr]::Zero
                # Exercise the native system Close action, like Alt+F4/caption
                # Close, with bounded synchronous delivery to this owned HWND.
                if($closeWindow -eq [IntPtr]::Zero -or [WebryftIdleWindow]::SendMessageTimeout($closeWindow,0x0112,[IntPtr]0xF060,[IntPtr]::Zero,2,5000,[ref]$closeResult) -eq [IntPtr]::Zero){throw "Cannot deliver system Close to owned idle window: $($app.Id)"}
                if(!$closeOwned.WaitForExit(10000)){throw "Owned idle test window did not close: $($app.Id)"}
            }
        }
    }
}finally{$env:WEBVIEW2_USER_DATA_FOLDER=$oldProfile;$env:RUNE_DIRS_ROOT=$oldRuneDirs}
