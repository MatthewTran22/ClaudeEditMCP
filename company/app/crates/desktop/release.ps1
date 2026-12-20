# Makes the release folder: the program and everything it finds beside itself. No installer.
#   ./crates/desktop/release.ps1 -Out <folder for the release>
# By default the program has Claude built in (editor-claude, copied as editor.exe, with editor-do.exe beside
# it, and editor-dev-claude.exe: the same without a window, for tests with their own home and ports).
# Add -WithoutClaude for the open source one, which is the editor alone.
# Needs: trunk and wasm-bindgen (see build-page.ps1), and the default (gnu) Rust toolchain.
param(
    [switch]$WithoutClaude,
    [string]$Out = "$PSScriptRoot\..\..\release",
    # Whisper, with its models. Copied as "tools".
    [string]$Tools = "$PSScriptRoot\..\..\..\..\editor\tools",
    # Folders holding ffmpeg.exe and ffprobe.exe. The first that has them is used.
    [string[]]$FfmpegFolders = @()
)
# Also looked in, when given: FFMPEG_DIR, the folder of any ffmpeg.exe on the PATH, and the Chocolatey one.
$FfmpegFolders = @($FfmpegFolders) + @($env:FFMPEG_DIR) + @(Get-Command ffmpeg.exe -ErrorAction SilentlyContinue | ForEach-Object { Split-Path $_.Source })
if ($env:ChocolateyInstall) { $FfmpegFolders += Join-Path $env:ChocolateyInstall "lib\ffmpeg\tools\ffmpeg\bin" }
$FfmpegFolders = @($FfmpegFolders | Where-Object { $_ })
# Programs write progress to stderr; their exit codes are what counts.
$ErrorActionPreference = "Continue"
$app = Resolve-Path "$PSScriptRoot\..\.."
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = (Join-Path ([System.IO.Path]::GetTempPath()) "edbuild") }

New-Item -ItemType Directory -Force $Out | Out-Null
$Out = Resolve-Path $Out

& "$app\build-page.ps1" --release --dist "$Out\web"
if (-not (Test-Path "$Out\web\simple\index.html")) { throw "the page did not build" }

Push-Location $app
try {
    if ($WithoutClaude) {
        cargo build -p editor-desktop --release --features custom-protocol
    } else {
        # The page is served from inside the program only with custom-protocol, which belongs to editor-desktop.
        cargo build -p editor-claude --release --features editor-desktop/custom-protocol --bin editor-claude --bin editor-do --bin editor-dev-claude
    }
    if ($LASTEXITCODE -ne 0) { throw "the program did not build" }
} finally { Pop-Location }

$built = "$env:CARGO_TARGET_DIR/release"
if ($WithoutClaude) {
    Copy-Item "$built/editor.exe" $Out -Force
} else {
    Copy-Item "$built/editor-claude.exe" "$Out/editor.exe" -Force
    Copy-Item "$built/editor-do.exe" $Out -Force
    Copy-Item "$built/editor-dev-claude.exe" $Out -Force
}
# Windows needs this beside the program to open its window.
Copy-Item "$built/WebView2Loader.dll" $Out -Force

# Copy-Item puts a folder inside the one that is already there, so these two are cleared first.
foreach ($folder in "tools", "sounds") { if (Test-Path "$Out\$folder") { Remove-Item "$Out\$folder" -Recurse -Force } }
if (Test-Path $Tools) { Copy-Item $Tools "$Out\tools" -Recurse -Force } else { Write-Warning "No tools folder at ${Tools}: words will not be written down." }
$ffmpeg = $FfmpegFolders | Where-Object { Test-Path "$_\ffmpeg.exe" } | Select-Object -First 1
if ($ffmpeg) { Copy-Item "$ffmpeg\ffmpeg.exe", "$ffmpeg\ffprobe.exe" $Out -Force } else { Write-Warning "ffmpeg.exe was not found: the program will look for it on the PATH." }
$sounds = "$app\crates\media\sounds"
if (Test-Path $sounds) { Copy-Item $sounds "$Out\sounds" -Recurse -Force } else { Write-Warning "No sounds folder." }
Write-Output "Release folder: $Out"
