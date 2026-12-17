# Builds the page. Usage: ./build-page.ps1 [--release] [--dist <your own folder>]
$env:PATH = "$PSScriptRoot\.tools\bin;$env:PATH"
Push-Location "$PSScriptRoot\ui\shell"
try { trunk build --offline @args } finally { Pop-Location }
