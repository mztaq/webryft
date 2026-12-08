param([switch]$SkipBrowserTest, [switch]$IsolatedDesktop, [ValidateSet('All','Split','Light','Compact','Live','Workflow')][string]$CaptureCase='All')
$ErrorActionPreference = 'Stop'
$privateDesktop = [bool]$IsolatedDesktop
if ($privateDesktop -and -not ('WebryftNativeDesktop' -as [type])) {
    Add-Type -Path (Join-Path $PSScriptRoot 'native-desktop.cs')
}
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
$restorePointer = !$privateDesktop -and [WebryftCapturePointer]::GetCursorPos([ref]$savedPointer)
$testAccount = $null
$testPassword = $null
$stationSecurity = $null
$accessGrants = @()
try {
if ($restorePointer) { [WebryftCapturePointer]::SetCursorPos(1, 1) | Out-Null }
$repo = Split-Path -Parent $PSScriptRoot
$project = Join-Path $repo 'experimental/rune'
$exe = Join-Path $project 'target/release/webryft.exe'
$artifacts = Join-Path $project 'artifacts/native'
New-Item -ItemType Directory -Force -Path $artifacts | Out-Null

function Grant-TestAccess([string]$Path, [System.Security.AccessControl.FileSystemRights]$Rights, [bool]$Directory) {
    $acl = Get-Acl -LiteralPath $Path
    $script:accessGrants += @{ Path=$Path; Sddl=$acl.GetSecurityDescriptorSddlForm([System.Security.AccessControl.AccessControlSections]::Access) }
    if ($Directory) {
        $rule = New-Object System.Security.AccessControl.FileSystemAccessRule($testAccount.SID, $Rights, 'ContainerInherit,ObjectInherit', 'None', 'Allow')
    } else {
        $rule = New-Object System.Security.AccessControl.FileSystemAccessRule($testAccount.SID, $Rights, 'Allow')
    }
    $acl.AddAccessRule($rule)
    Set-Acl -LiteralPath $Path -AclObject $acl
}
if ($privateDesktop -and $env:GITHUB_ACTIONS -eq 'true') {
    # Hosted Windows runners disable UAC. A filtered administrator token can
    # retain its elevation flag; use a temporary member of Users instead.
    $testPassword = [guid]::NewGuid().ToString('N') + 'aA!7'
    $secret = ConvertTo-SecureString $testPassword -AsPlainText -Force
    $testAccount = New-LocalUser -Name ('Wryft' + [guid]::NewGuid().ToString('N').Substring(0,10)) -Password $secret -AccountNeverExpires -PasswordNeverExpires
    Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $testAccount.Name
    $stationSecurity = [WebryftNativeDesktop]::GrantStation($testAccount.SID.Value)
    foreach ($relative in @('target/test-webview-profiles','target/test-user-data')) {
        $directory = Join-Path $project $relative
        New-Item -ItemType Directory -Force -Path $directory | Out-Null
        Grant-TestAccess $directory 'Modify' $true
    }
    Grant-TestAccess $artifacts 'Modify' $true
    Grant-TestAccess $exe 'ReadAndExecute' $false
    Grant-TestAccess (Join-Path $repo 'tests/fixtures/igcse-site') 'ReadAndExecute' $true
}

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
    # WebView2 browser processes can outlive their controller briefly. A profile
    # must not be reused by windows on different private desktops.
    $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $project ('target/test-webview-profiles/' + [guid]::NewGuid().ToString('N'))
    $browserLogPath = Join-Path $env:WEBVIEW2_USER_DATA_FOLDER 'browser.log'
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = $previousBrowserArguments + ' --enable-logging --v=1 --log-file="' + $browserLogPath + '"'
    try {
    New-Item -ItemType Directory -Force -Path $env:WEBVIEW2_USER_DATA_FOLDER | Out-Null
    $shot = Join-Path $artifacts "$Name.png"
    if (Test-Path -LiteralPath $shot) { [IO.File]::Delete($shot) }
    $commandArguments = (($Arguments + @('--capture-workspace', $shot)) | ForEach-Object { '"' + $_ + '"' }) -join ' '
    if ($privateDesktop) {
        $stdoutPath = Join-Path $artifacts "$Name.stdout.log"
        $stderrPath = Join-Path $artifacts "$Name.stderr.log"
        if ($testAccount) {
            $result = [WebryftNativeDesktop]::RunAsUser($exe, $commandArguments, $repo, $stdoutPath, $stderrPath, 60000, $testAccount.Name, $testPassword, $testAccount.SID.Value)
        } else {
            $result = [WebryftNativeDesktop]::Run($exe, $commandArguments, $repo, $stdoutPath, $stderrPath, 60000)
        }
        $stdout = [IO.File]::ReadAllText($stdoutPath)
        $stderr = [IO.File]::ReadAllText($stderrPath)
        $timedOut = $result.TimedOut
        $code = $result.ExitCode
    } else {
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
    }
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
    @{t=17; type='wheel'; key='properties'; dy=800},
    @{t=17.8; type='click'; key='dom-search'},
    @{t=18; type='key'; name='a'; cmd=$true},
    @{t=18.2; paste='headline'},
    @{t=19; type='click'; key='dom-15'}
)
$script = Join-Path $artifacts 'authoring-input.json'
[IO.File]::WriteAllText($script, (ConvertTo-Json -InputObject $events -Depth 5), (New-Object Text.UTF8Encoding($false)))
Invoke-Workspace -Name 'workspace-authoring' -Arguments @('--isolated', '--project', $site, '--open', (Join-Path $site 'index.html'), '--view', 'Design', '--select-element', 'headline', '--window-script', $script, '--capture-after', '23')
$original = [IO.File]::ReadAllText((Join-Path $fixture 'index.html'))
$expected = $original.Replace('A closer look at our coast.', 'Coastal science &amp; discovery').Replace('<h1 id="headline">', '<h1 style="color: #24685e;" id="headline">')
$saved = [IO.File]::ReadAllBytes((Join-Path $site 'index.html'))
if ([Convert]::ToBase64String($saved) -cne [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($expected))) { throw 'Actual authoring workflow did not preserve the expected HTML bytes' }
if ([Convert]::ToBase64String([IO.File]::ReadAllBytes((Join-Path $site 'styles/site.css'))) -cne [Convert]::ToBase64String([IO.File]::ReadAllBytes((Join-Path $fixture 'styles/site.css')))) { throw 'Visual element style changed an unrelated stylesheet' }
[IO.File]::WriteAllText((Join-Path $artifacts 'workflow-evidence.json'), (ConvertTo-Json @{ sourcePreserved=$true; textEdited=$true; cssEdited=$true; savedAndUndoRedo=$true; views=@('Code','Design','Split','Live'); project=$site }))
Write-Output 'Native authoring workflow passed: text, CSS, save, undo/redo and all four views'
} finally {
    $cleanupErrors = @()
    foreach ($grant in $accessGrants) {
        try {
            $acl = Get-Acl -LiteralPath $grant.Path
            $acl.SetSecurityDescriptorSddlForm($grant.Sddl, [System.Security.AccessControl.AccessControlSections]::Access)
            Set-Acl -LiteralPath $grant.Path -AclObject $acl
        } catch { $cleanupErrors += $_.Exception.Message }
    }
    try { if ($stationSecurity) { [WebryftNativeDesktop]::RestoreStation($stationSecurity) } } catch { $cleanupErrors += $_.Exception.Message }
    try { if ($testAccount) { Remove-LocalUser -SID $testAccount.SID } } catch { $cleanupErrors += $_.Exception.Message }
    $testPassword = $null
    $currentPointer = New-Object WebryftCapturePointer+Point
    if ($restorePointer -and [WebryftCapturePointer]::GetCursorPos([ref]$currentPointer) -and $currentPointer.X -eq 1 -and $currentPointer.Y -eq 1) {
        [WebryftCapturePointer]::SetCursorPos($savedPointer.X, $savedPointer.Y) | Out-Null
    }
    if ($cleanupErrors.Count) { throw ('Native test cleanup failed: ' + ($cleanupErrors -join '; ')) }
}
