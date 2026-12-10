param([string]$Name='current')
$ErrorActionPreference='Stop'
if ($Name -notmatch '^[a-zA-Z0-9_-]+$') { throw 'Use a simple benchmark name.' }
$repo=Split-Path -Parent $PSScriptRoot
$output=Join-Path $repo "experimental/rune/artifacts/compiler/$Name"
if (Test-Path -LiteralPath $output) {throw 'Use a new name: clean-build measurements require an empty target directory.'}
New-Item -ItemType Directory -Force -Path $output | Out-Null
$manifest=Join-Path $repo 'experimental/performance/Cargo.toml'
$oldFlags=$env:RUSTFLAGS
$rows=@()
function Build-Case([string]$label,[string]$profile,[string]$flags,[string]$features='') {
    # Windows PowerShell 5 treats redirected native stderr as ErrorRecords.
    # Native exit codes below remain authoritative for every build and run.
    $ErrorActionPreference='Continue'
    $env:RUSTFLAGS=$flags
    $target=Join-Path $output "target-$label"
    $arguments=@('+1.99.1','build','--locked','--manifest-path',$manifest,'--profile',$profile,'--target-dir',$target)
    if ($features) { $arguments+=@('--features',$features) }
    $clock=[Diagnostics.Stopwatch]::StartNew()
    & cargo @arguments *> (Join-Path $output "$label.clean.log")
    if ($LASTEXITCODE -ne 0) { throw "Build failed: $label" }
    $clean=$clock.Elapsed.TotalSeconds
    $clock.Restart()
    & cargo @arguments *> (Join-Path $output "$label.noop.log")
    if ($LASTEXITCODE -ne 0) { throw "No-op build failed: $label" }
    $noop=$clock.Elapsed.TotalSeconds
    $source=Join-Path $repo 'experimental/performance/src/main.rs'
    [IO.File]::SetLastWriteTimeUtc($source,[DateTime]::UtcNow)
    $clock.Restart()
    & cargo @arguments *> (Join-Path $output "$label.incremental.log")
    if ($LASTEXITCODE -ne 0) { throw "Incremental build failed: $label" }
    $incremental=$clock.Elapsed.TotalSeconds
    $exe=Join-Path $target "$profile/webryft-performance.exe"
    & $exe (Join-Path $output "$label.runtime.json") quick 2> (Join-Path $output "$label.runtime.log")
    if ($LASTEXITCODE -ne 0) { throw "Runtime failed: $label" }
    $script:rows += [ordered]@{label=$label;profile=$profile;rustflags=$flags;features=$features;cleanSeconds=$clean;noopSeconds=$noop;incrementalSeconds=$incremental;exeBytes=(Get-Item -LiteralPath $exe).Length}
    [IO.File]::WriteAllText((Join-Path $output 'builds.json'),(ConvertTo-Json -InputObject $script:rows -Depth 5))
    Write-Output "Measured compiler case $label (clean $([Math]::Round($clean,2)) s)"
}
try {
    Build-Case release release ''
    Build-Case thin thin ''
    Build-Case fat fat ''
    Build-Case single single ''
    Build-Case mimalloc release '' mimalloc
    $training=Join-Path $output 'pgo-training'
    New-Item -ItemType Directory -Force -Path $training | Out-Null
    Build-Case pgo-generate release "-Cprofile-generate=$training"
    $sysroot=(& rustc +1.99.1 --print sysroot).Trim()
    $llvm=Join-Path $sysroot 'lib/rustlib/x86_64-pc-windows-msvc/bin/llvm-profdata.exe'
    $profiles=@(Get-ChildItem -LiteralPath $training -Filter '*.profraw' | Select-Object -ExpandProperty FullName)
    if (!$profiles.Count) { throw 'PGO training emitted no profiles.' }
    $merged=Join-Path $output 'training.profdata'
    & $llvm merge -o $merged @profiles
    if ($LASTEXITCODE -ne 0) { throw 'PGO profile merge failed.' }
    Build-Case pgo-use release "-Cprofile-use=$merged -Cllvm-args=-pgo-warn-missing-function"
} finally { $env:RUSTFLAGS=$oldFlags }
