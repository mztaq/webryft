$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class WebryftChromeCheck {
 [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left,Top,Right,Bottom; }
 [StructLayout(LayoutKind.Sequential)] public struct Point { public int X,Y; }
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect r);
 [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h,out Rect r);
 [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h,ref Point p);
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h,IntPtr dc,uint flags);
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int cmd);
 [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
}
'@
$repo = (Split-Path -Parent $PSScriptRoot)
$exe = Join-Path $repo 'experimental/rune/target/release/webryft.exe'
$fixture = Join-Path $repo 'tests/fixtures/igcse-site/index.html'
$artifactFolder = Join-Path $repo 'experimental/rune/artifacts/native'
New-Item -ItemType Directory -Force -Path $artifactFolder | Out-Null
# The real window is required for OS hit-testing/state; headless layout cannot
# establish whether a second native caption remains above the rendered view.
$app = Start-Process -FilePath $exe -ArgumentList @('--isolated','--open',('"'+$fixture+'"'),'--view','Code') -WindowStyle Normal -PassThru -RedirectStandardOutput (Join-Path $artifactFolder 'chrome.stdout.log') -RedirectStandardError (Join-Path $artifactFolder 'chrome.stderr.log')
$null=$app.Handle
try {
    $deadline = [Diagnostics.Stopwatch]::StartNew()
    do { Start-Sleep -Milliseconds 100; $app.Refresh() } while ($app.MainWindowHandle -eq [IntPtr]::Zero -and $deadline.Elapsed.TotalSeconds -lt 10)
    if ($app.MainWindowHandle -eq [IntPtr]::Zero) { throw 'Missing native window' }
    $window = $app.MainWindowHandle
    $scale = [WebryftChromeCheck]::GetDpiForWindow($window) / 96.0
    function Hit([int]$X,[int]$Y) {
        $point = New-Object WebryftChromeCheck+Point
        $point.X=$X; $point.Y=$Y
        [WebryftChromeCheck]::ClientToScreen($window,[ref]$point) | Out-Null
        [WebryftChromeCheck]::SendMessage($window,0x84,[IntPtr]::Zero,[IntPtr](($point.Y -shl 16) -bor ($point.X -band 65535))).ToInt32()
    }
    $client=New-Object WebryftChromeCheck+Rect
    $ready = [Diagnostics.Stopwatch]::StartNew()
    do {
        # Process.MainWindowHandle is cached. Refresh it before OS queries and
        # before posting a close request, so startup handles cannot remain stale.
        $app.Refresh()
        $window=$app.MainWindowHandle
        $scale=[WebryftChromeCheck]::GetDpiForWindow($window)/96.0
        [WebryftChromeCheck]::GetClientRect($window,[ref]$client) | Out-Null
        if ((Hit ([int](500*$scale)) ([int](22*$scale))) -eq 2 -and
            (Hit ([int](150*$scale)) ([int](22*$scale))) -eq 1 -and
            (Hit ($client.Right-[int](69*$scale)) ([int](22*$scale))) -eq 9) { break }
        Start-Sleep -Milliseconds 100
    } while ($ready.Elapsed.TotalSeconds -lt 20)
    if ((Hit ([int](500*$scale)) ([int](22*$scale))) -ne 2) { throw 'Empty toolbar space is not HTCAPTION' }
    if ((Hit ([int](150*$scale)) ([int](22*$scale))) -ne 1) { throw 'File menu did not retain HTCLIENT input' }
    if ((Hit ($client.Right-[int](69*$scale)) ([int](22*$scale))) -ne 9) { throw 'Maximize button is not HTMAXBUTTON for Windows snap' }
    $rect=New-Object WebryftChromeCheck+Rect
    [WebryftChromeCheck]::GetWindowRect($window,[ref]$rect) | Out-Null
    $origin=New-Object WebryftChromeCheck+Point
    [WebryftChromeCheck]::ClientToScreen($window,[ref]$origin) | Out-Null
    if ($origin.Y-$rect.Top -gt 8*$scale) { throw 'The duplicate Windows caption is still present' }
    $bitmap=New-Object Drawing.Bitmap ($rect.Right-$rect.Left),($rect.Bottom-$rect.Top)
    $graphics=[Drawing.Graphics]::FromImage($bitmap)
    $dc=$graphics.GetHdc()
    try { if (![WebryftChromeCheck]::PrintWindow($window,$dc,2)) { throw 'PrintWindow failed' } }
    finally { $graphics.ReleaseHdc($dc) }
    $bitmap.Save((Join-Path $repo 'experimental/rune/artifacts/native/titlebar-window.png'),[Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose(); $bitmap.Dispose()
    function Wait-WindowState([scriptblock]$Condition,[string]$Name) {
        $watch = [Diagnostics.Stopwatch]::StartNew()
        do {
            if (& $Condition) { return }
            Start-Sleep -Milliseconds 50
        } while ($watch.Elapsed.TotalSeconds -lt 5)
        throw "Native $Name failed"
    }
    [WebryftChromeCheck]::PostMessage($window,0x112,[IntPtr]0xf030,[IntPtr]::Zero) | Out-Null
    Wait-WindowState { [WebryftChromeCheck]::IsZoomed($window) } 'maximize'
    [WebryftChromeCheck]::PostMessage($window,0x112,[IntPtr]0xf120,[IntPtr]::Zero) | Out-Null
    Wait-WindowState { ![WebryftChromeCheck]::IsZoomed($window) } 'restore'
    [WebryftChromeCheck]::PostMessage($window,0x112,[IntPtr]0xf020,[IntPtr]::Zero) | Out-Null
    Wait-WindowState { [WebryftChromeCheck]::IsIconic($window) } 'minimize'
    [WebryftChromeCheck]::ShowWindow($window,9) | Out-Null
    Write-Output ('Native chrome passed: caption offset=' + ($origin.Y-$rect.Top) + ', drag, menu input, maximize snap hit-test, maximize/restore/minimize.')
} catch {
    # Keep the original assertion visible if cleanup also fails.
    Write-Output "Chrome diagnostic: PID $($app.Id), HWND $window, scale $scale, client $($client.Right)x$($client.Bottom)"
    Write-Error -ErrorRecord $_ -ErrorAction Continue
    throw
} finally {
    $app.Refresh()
    if (!$app.HasExited) { $app.CloseMainWindow() | Out-Null; if (!$app.WaitForExit(5000)) { throw 'Owned inspection window failed to close cleanly' } }
}
