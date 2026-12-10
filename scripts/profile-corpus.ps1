param([string]$Name='engineering-corpus', [Parameter(Mandatory=$true)][string]$Corpus)
$ErrorActionPreference='Stop'
$corpusPath=(Resolve-Path -LiteralPath $Corpus).Path
if ($Name -notmatch '^[a-zA-Z0-9_-]+$') {throw 'Use a simple measurement name.'}
$profile=Join-Path $PSScriptRoot 'profile-views.ps1'
# Serial measurements: do not run this alongside compilation or other benchmarks.
foreach($bytes in @(10240,102400,1048576,5242880,16777216)) {
    $sitePath=Join-Path $corpusPath ([string]$bytes)
    foreach($extension in @('css','js')) {
        & $profile -Name "$Name-$extension-$bytes" -Runs 1 -Site $sitePath -Document "large.$extension" -View Code -Samples 8
        if (!$?) {throw "Source measurement failed: $extension $bytes"}
    }
    & $profile -Name "$Name-html-$bytes" -Runs 1 -Site $sitePath -Samples 40
    if (!$?) {throw "HTML measurement failed: $bytes"}
}
foreach($workload in @('elements-1000','elements-10000','elements-50000','image-heavy','script-heavy')) {
    & $profile -Name "$Name-$workload" -Runs 1 -Site (Join-Path $corpusPath $workload) -Samples 40
    if (!$?) {throw "Website measurement failed: $workload"}
}
