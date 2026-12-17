# Lab: the editor with two tools

The same editor as `../editor`, but Claude gets two tools instead of nine: `search` (look up details) and `execute` (run a small JavaScript script).

## Start

Needs `ffmpeg` on the PATH. Whisper is borrowed from `../editor/tools`, and only used for new videos.

In PowerShell, from this folder:

    $p = Start-Process .\lab.exe -WorkingDirectory $PWD -WindowStyle Hidden -PassThru; $p.Id | Out-File pid.txt -Encoding ascii

- Page to watch clips: http://localhost:4350
- Connect Claude Code: `claude mcp add --transport http lab http://127.0.0.1:4350/mcp`
- Stop: `Stop-Process -Id (Get-Content pid.txt)`

After a restart no video is open. `open_video("C:/Users/yourl/Downloads/videoplayback.mp4")` is instant, because its words are saved in `library`.

## Build

    $env:CARGO_TARGET_DIR = "C:/Users/yourl/AppData/Local/Temp/edlab"; cargo test --release; cargo build --release

Stop the program, then copy `lab.exe` from `release` in that folder to here. Needs gcc for the JavaScript engine.

## Where things are

- `src/execute.txt`: what Claude reads about `execute`. Paid for in every chat, so keep it short.
- `src/help.rs`: the pages `search` gives.
- `src/script.rs`: runs a script, with all limits at the top (5 seconds, 64 MB, 60,000 letters, 6 pictures).
- `src/prelude.js`: the commands as a script sees them.
- `src/project.rs`, `src/video.rs`, `src/page.rs`: from the demo. The only change is that a clip remembers what Claude asked for.
