param([switch]$SkipBrowserTest, [ValidateSet('All','Split','Light','Compact','Live','Insert','Workflow')][string]$CaptureCase='All')
$ErrorActionPreference = 'Stop'
if (-not ('WebryftCapturePointer' -as [type])) {
    Add-Type -TypeDefinition @'
using System.Runtime.InteropServices;
public static class WebryftCapturePointer {
    [StructLayout(LayoutKind.Sequential)] public struct Point { public int X; public int Y; }
    [DllImport("user32.dll")] public static extern bool GetCursorPos(out Point point);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool ShowWindow(System.IntPtr window, int command);
    [DllImport("user32.dll", SetLastError=true)] public static extern bool SetWindowPos(System.IntPtr window, System.IntPtr after, int x, int y, int width, int height, uint flags);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr window);
    [DllImport("user32.dll")] public static extern bool RedrawWindow(System.IntPtr window, System.IntPtr rectangle, System.IntPtr region, uint flags);
}
'@
}
$savedPointer = New-Object WebryftCapturePointer+Point
$restorePointer = [WebryftCapturePointer]::GetCursorPos([ref]$savedPointer)
try {
    if ($restorePointer) { [WebryftCapturePointer]::SetCursorPos(1, 1) | Out-Null }
    $repo = Split-Path -Parent $PSScriptRoot
    $project = Join-Path $repo 'experimental/rune'
    $exe = Join-Path $project 'target/release/webryft.exe'
    $artifacts = Join-Path $project 'artifacts/native'
    New-Item -ItemType Directory -Force -Path $artifacts | Out-Null

    if (!$SkipBrowserTest) {
        & cargo +1.99.1 test --manifest-path (Join-Path $repo 'Cargo.toml') --locked -p websmith-html -p websmith-css -p websmith-renderer
        if ($LASTEXITCODE -ne 0) { throw 'Native browser/source tests failed' }
    }

    function Invoke-Workspace([string]$Name, [string[]]$Arguments) {
        $previousProfile = $env:WEBVIEW2_USER_DATA_FOLDER
        $previousBrowserArguments = $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS
        $previousCpuFirst = $env:RUNE_CPU_FIRST
        # Pinned Rune starts window-script's clock from GPU acquisition. Its Auto
        # policy stays on the CPU on software-only CI, so require the GPU path for
        # replay. The four non-scripted native captures retain the adaptive default.
        if ($Arguments -contains '--window-script') { $env:RUNE_CPU_FIRST = 'off' }
        # WebView2 browser processes can outlive their controller briefly. Use a
        # fresh profile for every capture and preserve personal browsing data.
        $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $project ('target/test-webview-profiles/' + [guid]::NewGuid().ToString('N'))
        $browserLogPath = Join-Path $env:WEBVIEW2_USER_DATA_FOLDER 'browser.log'
        $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = $previousBrowserArguments + ' --enable-logging --v=1 --log-file="' + $browserLogPath + '"'
        try {
            New-Item -ItemType Directory -Force -Path $env:WEBVIEW2_USER_DATA_FOLDER | Out-Null
            $shot = Join-Path $artifacts "$Name.png"
            if (Test-Path -LiteralPath $shot) { [IO.File]::Delete($shot) }
            $commandArguments = (($Arguments + @('--capture-workspace', $shot)) | ForEach-Object { '"' + $_ + '"' }) -join ' '
            $info = New-Object System.Diagnostics.ProcessStartInfo
            $info.FileName = $exe
            $info.Arguments = $commandArguments
            $info.UseShellExecute = $false
            $info.CreateNoWindow = $true
            # Test the actual visible application; hidden-window occlusion can suspend
            # WebView2's compositor and does not represent an interactive authoring window.
            $info.WindowStyle = [System.Diagnostics.ProcessWindowStyle]::Normal
            $info.RedirectStandardOutput = $true
            $info.RedirectStandardError = $true
            $process = New-Object System.Diagnostics.Process
            $process.StartInfo = $info
            if (!$process.Start()) { throw "Cannot start native workspace: $Name" }
            $stdoutTask = $process.StandardOutput.ReadToEndAsync()
            $stderrTask = $process.StandardError.ReadToEndAsync()
            # Rune's native replay starts after a presented frame. A CI desktop may
            # leave a newly created window covered, although offscreen GPU capture works.
            # Make this owned test window visible and topmost before replay's first frame;
            # never bypass the native replay or its exact-byte assertions.
            $windowWait = [Diagnostics.Stopwatch]::StartNew()
            do {
                $process.Refresh()
                $window = $process.MainWindowHandle
                if ($window -ne [IntPtr]::Zero -or $process.HasExited) { break }
                Start-Sleep -Milliseconds 50
            } while ($windowWait.Elapsed.TotalSeconds -lt 8)
            if ($window -ne [IntPtr]::Zero) {
                [WebryftCapturePointer]::ShowWindow($window, 9) | Out-Null
                if (![WebryftCapturePointer]::SetWindowPos($window, [IntPtr](-1), 0, 0, 0, 0, 0x0041)) {
                    $process.Kill()
                    throw "Cannot present native test window: $Name"
                }
                [WebryftCapturePointer]::SetForegroundWindow($window) | Out-Null
                [WebryftCapturePointer]::RedrawWindow($window, [IntPtr]::Zero, [IntPtr]::Zero, 0x0185) | Out-Null
            }
            $timedOut = !$process.WaitForExit(60000)
            if ($timedOut) { $process.Kill(); $process.WaitForExit() }
            $stdout = $stdoutTask.GetAwaiter().GetResult()
            $stderr = $stderrTask.GetAwaiter().GetResult()
            $code = $process.ExitCode
            $process.Dispose()
            [IO.File]::WriteAllText((Join-Path $artifacts "$Name.stdout.log"), $stdout)
            [IO.File]::WriteAllText((Join-Path $artifacts "$Name.stderr.log"), $stderr)
            if ($timedOut) { throw "Native workspace timed out: $Name`n$stdout`n$stderr" }
            if ($code -ne 0 -or $stdout.Contains('rune-script-error') -or $stderr.Contains('Workspace capture:') -or $stderr.Contains('application icon:') -or $stderr.Contains('Native preview error:')) {
                $browserLog = ''
                if (Test-Path -LiteralPath $browserLogPath) {
                    Copy-Item -LiteralPath $browserLogPath -Destination (Join-Path $artifacts "$Name.browser.log")
                    $browserLog = (Get-Content -LiteralPath $browserLogPath -Tail 40) -join "`n"
                }
                throw "Native workspace failed: $Name ($code)`n$stdout`n$stderr`n$browserLog"
            }
            if ($Arguments -contains '--window-script' -and !$stdout.Contains('rune-script-done')) {
                throw "Native replay did not finish: $Name`n$stdout`n$stderr"
            }
            if (!(Test-Path -LiteralPath $shot)) { throw "Missing actual-window capture: $Name" }
            $bytes = [IO.File]::ReadAllBytes($shot)
            if ($bytes.Length -lt 10000 -or $bytes[0] -ne 137 -or $bytes[1] -ne 80) { throw "Invalid workspace PNG: $Name" }
            Write-Output "Captured native $Name"
        } finally {
            $env:WEBVIEW2_USER_DATA_FOLDER = $previousProfile
            $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = $previousBrowserArguments
            $env:RUNE_CPU_FIRST = $previousCpuFirst
        }
    }

    $fixture = (Resolve-Path -LiteralPath (Join-Path $repo 'tests/fixtures/igcse-site')).Path
    $common = @('--isolated', '--project', $fixture, '--open', (Join-Path $fixture 'index.html'))
    if ($CaptureCase -in @('All','Split')) { Invoke-Workspace -Name 'workspace-split' -Arguments ($common + @('--view', 'Split', '--select-element', 'headline')) }
    if ($CaptureCase -in @('All','Light')) { Invoke-Workspace -Name 'workspace-design-light' -Arguments ($common + @('--view', 'Design', '--scene', 'light', '--select-element', 'headline', '--size', '1600x1000')) }
    if ($CaptureCase -in @('All','Compact')) { Invoke-Workspace -Name 'workspace-design-compact' -Arguments ($common + @('--view', 'Design', '--size', '760x560', '--select-element', 'headline')) }
    if ($CaptureCase -in @('All','Live')) { Invoke-Workspace -Name 'workspace-live' -Arguments ($common + @('--view', 'Live')) }
    if ($CaptureCase -in @('All','Insert')) {
        $insertEvents = @(
            # Rune's pinned native replay clock starts at GPU acquisition. WARP
            # can spend several seconds compiling its first pipelines afterwards.
            # Leave warmup before input, and a frame gap between dependent menus
            # and dialogs: native replay does not implement await-key barriers.
            @{t=12; type='click'; key='menu-Insert-trigger'},
            @{t=15; type='click'; key='menu-insert-table'},
            @{t=18; type='click'; key='table-grid-4-3'},
            @{t=20; type='click'; key='insert-third'},
            @{t=21; paste='Coastal observations'},
            @{t=22; type='click'; key='table-header-column'},
            @{t=23; type='move'; x=1; y=1}
        )
        $insertScript = Join-Path $artifacts 'insert-input.json'
        [IO.File]::WriteAllText($insertScript, (ConvertTo-Json -InputObject $insertEvents -Depth 5), (New-Object Text.UTF8Encoding($false)))
        Invoke-Workspace -Name 'workspace-insert-table' -Arguments ($common + @('--view', 'Design', '--window-script', $insertScript, '--capture-after', '26'))
    }
    if ($CaptureCase -notin @('All','Workflow')) { return }

    # A real Rune window replays actual UI inputs while WebView2 renders the website.
    # Work in a separate copy: original fixtures and user projects are never modified.
    $site = Join-Path $artifacts ('workflow-' + [guid]::NewGuid().ToString('N'))
    Copy-Item -LiteralPath $fixture -Destination $site -Recurse
    $events = @(
        @{t=5; type='click'; key='mode-Design'},
        @{t=6; type='click'; key='element-text'},
        @{t=6.2; type='key'; name='a'; cmd=$true},
        @{t=6.4; paste='Coastal science & discovery'},
        @{t=6.8; type='click'; key='apply-text'},
        @{t=8; type='wheel'; key='properties'; dy=-300},
        @{t=8.8; type='click'; key='css-value'},
        @{t=9; type='key'; name='a'; cmd=$true},
        @{t=9.2; paste='#24685e'},
        @{t=9.6; type='click'; key='apply-css'},
        @{t=10.5; type='key'; name='s'; cmd=$true},
        @{t=11.5; type='click'; key='mode-Code'},
        @{t=12; type='click'; key='source-1'},
        @{t=12.2; type='key'; name='z'; cmd=$true},
        @{t=12.6; type='key'; name='y'; cmd=$true},
        @{t=13; type='key'; name='s'; cmd=$true},
        @{t=14; type='click'; key='mode-Split'},
        @{t=15; type='click'; key='mode-Live'},
        @{t=16; type='click'; key='mode-Design'},
        @{t=17; type='click'; key='insert-tools'},
        @{t=17.8; type='click'; key='insert-paragraph'},
        @{t=19; type='click'; key='mode-Code'},
        @{t=19.2; type='click'; key='source-1'},
        @{t=19.4; type='key'; name='z'; cmd=$true},
        @{t=19.7; type='key'; name='s'; cmd=$true},
        @{t=20.2; type='click'; key='mode-Design'},
        @{t=21; type='click'; key='insert-table'},
        @{t=21.4; type='click'; key='table-grid-4-3'},
        @{t=21.8; type='click'; key='insert-third'},
        @{t=22; paste='Coast & tide'},
        @{t=22.4; type='click'; key='table-header-column'},
        @{t=22.8; type='click'; key='insert-confirm'},
        @{t=24; type='click'; key='mode-Code'},
        @{t=24.5; type='click'; key='source-1'},
        @{t=24.8; type='key'; name='z'; cmd=$true},
        @{t=25.2; type='key'; name='y'; cmd=$true},
        @{t=25.6; type='key'; name='s'; cmd=$true},
        @{t=26.4; type='click'; key='format-code'},
        @{t=26.8; type='click'; key='source-1'},
        @{t=27; type='key'; name='z'; cmd=$true},
        @{t=27.5; type='key'; name='s'; cmd=$true},
        @{t=28; type='click'; key='mode-Split'},
        @{t=29; type='click'; key='mode-Live'},
        @{t=30; type='click'; key='mode-Design'},
        @{t=31; type='move'; x=1; y=1}
    )
    # Keep the existing interactions after the software-GPU startup warmup; give
    # the newly mounted table dialog a full frame gap before its grid input.
    foreach ($event in $events) {
        $event.t += 10
        if ($event.t -ge 31.4) { $event.t += 2 }
    }
    $script = Join-Path $artifacts 'authoring-input.json'
    [IO.File]::WriteAllText($script, (ConvertTo-Json -InputObject $events -Depth 5), (New-Object Text.UTF8Encoding($false)))
    Invoke-Workspace -Name 'workspace-authoring' -Arguments @('--isolated', '--project', $site, '--open', (Join-Path $site 'index.html'), '--view', 'Design', '--select-element', 'headline', '--window-script', $script, '--capture-after', '46')
    $original = [IO.File]::ReadAllText((Join-Path $fixture 'index.html'))
    $expected = $original.Replace('A closer look at our coast.', 'Coastal science &amp; discovery').Replace('<h1 id="headline">', '<h1 style="color: #24685e;" id="headline">')
    $tableLines = @('<table>', '    <caption>Coast &amp; tide</caption>', '    <thead>', '        <tr>')
    foreach ($column in 1..3) { $tableLines += "            <th scope=`"col`">Heading $column</th>" }
    $tableLines += @('        </tr>', '    </thead>', '    <tbody>')
    foreach ($row in 1..3) {
        $tableLines += @('        <tr>', "            <th scope=`"row`">Row $row</th>", '            <td></td>', '            <td></td>', '        </tr>')
    }
    $tableLines += @('    </tbody>', '</table>')
    $newline = if ($original.Contains("`r`n")) { "`r`n" } else { "`n" }
    $table = $tableLines -join $newline
    $expected = $expected.Replace('Coastal science &amp; discovery</h1>', "Coastal science &amp; discovery</h1>$newline$table$newline")
    $saved = [IO.File]::ReadAllBytes((Join-Path $site 'index.html'))
    if ([Convert]::ToBase64String($saved) -cne [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($expected))) { throw 'Actual authoring workflow did not preserve the expected HTML bytes' }
    if ([Convert]::ToBase64String([IO.File]::ReadAllBytes((Join-Path $site 'styles/site.css'))) -cne [Convert]::ToBase64String([IO.File]::ReadAllBytes((Join-Path $fixture 'styles/site.css')))) { throw 'Visual element style changed an unrelated stylesheet' }
    [IO.File]::WriteAllText((Join-Path $artifacts 'workflow-evidence.json'), (ConvertTo-Json @{ sourcePreserved=$true; textEdited=$true; cssEdited=$true; tableInserted=$true; tableRows=4; tableColumns=3; savedAndUndoRedo=$true; views=@('Code','Design','Split','Live'); project=$site }))
    Write-Output 'Native authoring workflow passed: text, CSS, configured table, save, undo/redo and all four views'
} finally {
    $currentPointer = New-Object WebryftCapturePointer+Point
    if ($restorePointer -and [WebryftCapturePointer]::GetCursorPos([ref]$currentPointer) -and $currentPointer.X -eq 1 -and $currentPointer.Y -eq 1) {
        [WebryftCapturePointer]::SetCursorPos($savedPointer.X, $savedPointer.Y) | Out-Null
    }
}
