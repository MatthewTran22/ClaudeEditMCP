# Builds the page, and the simple window's page beside it (in <dist>/simple).
# Usage: ./build-page.ps1 [--release] [--dist <your own folder>]
$ErrorActionPreference = "Continue"
$env:PATH = "$PSScriptRoot\.tools\bin;$env:PATH"
$dist = "$PSScriptRoot\ui\shell\dist"
$release = @()
for ($i = 0; $i -lt $args.Count; $i++) {
    if ($args[$i] -eq "--dist") { $dist = $args[++$i] }
    elseif ($args[$i] -eq "--release") { $release = @("--release") }
    else { throw "unknown option $($args[$i])" }
}
# The big page first: Trunk empties its folder, and the simple page lives inside it.
Push-Location "$PSScriptRoot\ui\shell"
try { trunk build --offline @release --dist $dist; if ($LASTEXITCODE -ne 0) { exit 1 } } finally { Pop-Location }
Push-Location "$PSScriptRoot\ui\simple"
try { trunk build --offline @release --dist "$dist\simple" } finally { Pop-Location }
