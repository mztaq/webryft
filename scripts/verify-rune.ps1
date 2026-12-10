param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$project = Join-Path $repo 'experimental/rune'
$manifest = Join-Path $project 'Cargo.toml'
$artifacts = Join-Path $project 'artifacts'
& python (Join-Path $PSScriptRoot 'prepare-rune.py')
if ($LASTEXITCODE -ne 0) { throw 'Preparing the pinned Rune dependency failed' }
New-Item -ItemType Directory -Force -Path $artifacts | Out-Null

function Invoke-Cargo([string[]]$Arguments) {
    & cargo +1.99.1 @Arguments
    if ($LASTEXITCODE -ne 0) { throw "cargo failed: $Arguments" }
}

if (!$SkipBuild) {
    Invoke-Cargo -Arguments @('fmt', '--manifest-path', $manifest, '--', '--check')
    Invoke-Cargo -Arguments @('check', '--manifest-path', $manifest, '--locked', '--all-targets')
    Invoke-Cargo -Arguments @('clippy', '--manifest-path', $manifest, '--locked', '--all-targets', '--', '-D', 'warnings')
    Invoke-Cargo -Arguments @('test', '--manifest-path', $manifest, '--locked')
    Invoke-Cargo -Arguments @('build', '--manifest-path', $manifest, '--locked', '--release')
}

$exe = Join-Path $project 'target/release/webryft.exe'
$matrix = @(
    @('home', '1320x850', '1'), @('light', '1320x850', '1'),
    @('editor', '1320x850', '1'), @('editor-light', '1320x850', '1'),
    @('formats', '1000x700', '1'), @('palette', '1320x850', '1'),
    @('home', '760x560', '1'), @('editor', '760x560', '1'), @('palette', '760x560', '1'),
    @('home', '1600x1000', '2'), @('editor-light', '1600x1000', '2'),
    @('settings', '1320x850', '1'), @('settings-light', '1320x850', '1'), @('settings', '760x560', '1'),
    @('table', '1320x850', '1'), @('table-light', '1320x850', '1'), @('table', '760x560', '1'), @('table-light', '1600x1000', '2')
)
foreach ($case in $matrix) {
    $scene, $size, $scale = $case
    $name = "${scene}-${size}-${scale}x"
    $shot = Join-Path $artifacts "$name.png"
    $tree = Join-Path $artifacts "$name.json"
    $arguments = @('--snap', "`"$shot`"", '--tree', "`"$tree`"", '--size', $size, '--scale', $scale, '--at', '1', '--settle')
    if ($scene -ne 'home') { $arguments += @('--scene', $scene) }
    $process = Start-Process -FilePath $exe -ArgumentList $arguments -WindowStyle Hidden -PassThru
    if (!$process.WaitForExit(90000)) { $process.Kill(); throw "Rune capture timed out: $name" }
    if ($process.ExitCode -ne 0) { throw "Rune capture failed: $name ($($process.ExitCode))" }
    if (!(Test-Path -LiteralPath $shot) -or !(Test-Path -LiteralPath $tree)) { throw "Missing capture: $name" }
    $layout = Get-Content -Raw -LiteralPath $tree | ConvertFrom-Json
    if ($layout.warnings.Count -gt 0) { throw "Rune layout warnings: $name`: $($layout.warnings -join ', ')" }
    Write-Output "Captured $name"
}
Write-Output "Rune validation artifacts: $artifacts"
& (Join-Path $PSScriptRoot 'verify-authoring.ps1')
& (Join-Path $PSScriptRoot 'verify-chrome.ps1')
