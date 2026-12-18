# Downloads one whole Twitch VOD as a single MP4, into your Videos\vods folder.
#
#   .\get-vod.ps1 https://www.twitch.tv/videos/2956082200
#   .\get-vod.ps1 https://www.twitch.tv/videos/2956082200 -Height 1080
#   .\get-vod.ps1 https://www.twitch.tv/videos/2956082200 -Check      (only shows length and size, downloads nothing)
#
# If it stops halfway (internet drops, you close the window), run the same line again: it carries on.
param(
    [Parameter(Mandatory)][string]$Url,
    [int]$Height = 720,
    [string]$To = (Join-Path $env:USERPROFILE 'Videos\vods'),
    [switch]$Check
)
$ErrorActionPreference = 'Stop'

if ($Url -notmatch '^https://(www\.)?twitch\.tv/videos/\d+') { throw "That is not a Twitch VOD link: $Url" }
if (-not (Get-Command yt-dlp -ErrorAction SilentlyContinue)) { throw 'yt-dlp is not installed.' }
if (-not (Get-Command ffmpeg -ErrorAction SilentlyContinue)) { throw 'ffmpeg is not installed.' }

# The best picture that is not taller than asked, with its sound.
$format = "bestvideo[height<=$Height]+bestaudio/best[height<=$Height]/best"

if ($Check) {
    yt-dlp --no-playlist -f $format --print "%(title)s" --print "Length: %(duration_string)s" `
        --print "Picture: %(height)sp %(fps)s fps" --print "Size, about: %(filesize_approx,filesize|unknown)s bytes" $Url
    exit $LASTEXITCODE
}

New-Item -ItemType Directory -Force $To | Out-Null
$freeGB = [math]::Round((Get-PSDrive ((Resolve-Path $To).Drive.Name)).Free / 1GB)
Write-Host "Saving to $To ($freeGB GB free). An 8 hour stream at ${Height}p is roughly $([math]::Round($Height / 720 * 10)) to $([math]::Round($Height / 720 * 16)) GB."

# -N 8: eight pieces at a time, which is what makes a long VOD quick.
# No part of the file is re-encoded, so the picture and sound stay exactly as Twitch has them.
yt-dlp --no-playlist -f $format -N 8 --continue --retries 20 --fragment-retries 20 `
    --merge-output-format mp4 --restrict-filenames `
    -o (Join-Path $To '%(uploader)s-%(upload_date)s-%(id)s.%(ext)s') $Url
if ($LASTEXITCODE -ne 0) { throw 'The download did not finish. Run the same line again to carry on.' }

Write-Host "Done. The video is in $To"
