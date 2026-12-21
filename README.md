# Claude Video Editor

A desktop video editor, written in Rust (Tauri 2 and Leptos), that a person's own Claude operates through MCP. Claude gets two tools, `search` and `execute`. Videos never leave the computer.

## How it works

- You edit by hand on a timeline with lanes for video, images, titles, captions and sound, with undo and redo.
- Your own Claude, on any plan, connects through MCP and does the same work: it reads the words of a long recording, cuts, adds zooms, sounds, titles and captions, and exports.
- `search` finds what the editor can do. `execute` runs a small script against the open project, so many steps happen in one call and cost few tokens.
- Speech to text (Whisper) and rendering (ffmpeg) run on your computer. Claude cannot open files, run programs or permanently delete anything.

## Status

A working preview on Windows, not a released product. There is no installer, no accounts and no sign-in, and Claude reaches the app through a local MCP address only.

Works:
- Importing long recordings (tested on 2.5 hour and 8.5 hour files) and playing them at once.
- Words on request, captions, trimming, splitting, moving, deleting, undo and redo, export.
- One timeline with the edited reel on the left and the raw footage on the right, and highlighting a stretch across all lanes to delete it.
- Claude's two tools over a local MCP address, with an Allow prompt for each new connection.

Not built:
- Accounts, sign-in, payments, installers and updates.
- The hosted bridge that lets Claude on the web reach your computer (`bridge/` is an undeployed prototype).
- Applying effects to a highlighted stretch, and the polish listed in the build report under "Still different from the mock, or left".

## Requirements

- Windows 10 or 11.
- An Nvidia RTX-class graphics card.
- To build: the default (GNU) Rust toolchain, Trunk, wasm-bindgen, ffmpeg and ffprobe, and a Whisper `tools` folder (see "Tools you need").

## Build and run from source

These steps come from `company/app/crates/desktop/release.ps1`, `company/app/build-page.ps1` and the team notes. They have not been re-run for this README.

```powershell
cd company\app
# Builds the page and the program into a release folder (editor.exe, editor-do.exe, ffmpeg, sounds, tools)
.\crates\desktop\release.ps1 -Out <your release folder>
# The editor without the Claude connection:
.\crates\desktop\release.ps1 -Out <your release folder> -WithoutClaude
```

- `release.ps1` copies the `whisper` and `models` folders from the repository's `tools` folder (override with `-Tools <folder>` or the environment variable `EDITOR_TOOLS`). See "Tools you need" below.
- `release.ps1` copies `ffmpeg.exe` and `ffprobe.exe` from the first folder that has them: `-FfmpegFolders`, then `FFMPEG_DIR`, then the folder of any `ffmpeg.exe` on the PATH, then the Chocolatey one (`%ChocolateyInstall%\lib\ffmpeg\tools\ffmpeg\bin`).
- `build-page.ps1` puts `company/app/.tools/bin` first on the PATH, then runs `trunk build --offline` and needs `wasm-bindgen` there. See "Build tools you need" below.
- Set `CARGO_TARGET_DIR` to a short path outside any synced folder to avoid long-path errors. Build rules are in [company/DEVELOPMENT_RULES.md](company/DEVELOPMENT_RULES.md).
- Tests: `cargo test --workspace --no-fail-fast` from `company/app`.

## Tools you need

The `tools` folder at the top of the repository is git-ignored and not uploaded. Put these in it:

```
tools/
  whisper/
    whisper-cli.exe
    ggml.dll, ggml-base.dll, ggml-cuda.dll, ggml-cpu-*.dll (nine of them), whisper.dll, llama.dll, parakeet.dll, SDL2.dll
    cublas64_12.dll, cublasLt64_12.dll, cudart64_12.dll, nvblas64_12.dll, nvrtc64_120_0.dll, nvrtc-builtins64_124.dll
  models/
    turbo.bin
    vad.bin
```

- `whisper/` is whisper.cpp for Windows built with CUDA: `whisper-cli.exe` and its DLLs, 23 files, 1.3 GB.
- It comes from the Windows CUDA 12 build in the whisper.cpp project's GitHub releases. The exact release is not recorded.
- `ggml-cuda.dll` is what makes it run on the graphics card. Without a `ggml-cuda.dll` or `ggml-vulkan.dll` beside it, Whisper runs on the processor and is over a hundred times slower.
- `models/turbo.bin` is Whisper large-v3-turbo, quantised Q5_0, 574 MB. The app expects exactly this file name.
- It comes from the whisper.cpp model files on Hugging Face (`ggerganov/whisper.cpp`). The exact file name that was downloaded is not recorded.
- `models/vad.bin` (0.9 MB) is a voice-activity model. The program does not read it today; it is not needed.
- `ffmpeg.exe` and `ffprobe.exe` are not in `tools`. They come from the PATH or `FFMPEG_DIR` (see above) and are copied beside `editor.exe`.
- The build copies only `whisper/` and `models/`. Any other folder in `tools` is ignored.
- If `whisper/whisper-cli.exe` or `models/turbo.bin` is missing, `release.ps1` warns, names the missing file and the folder it looked in, and builds a release without speech-to-text.
- A program started from a build folder looks for Whisper in `EDITOR_TOOLS`, then in a `tools` folder beside `editor.exe`, then in the repository's `tools` folder.

## Build tools you need

- Trunk, found on the PATH. Version used: 0.22.2.
- `wasm-bindgen.exe` in `company/app/.tools/bin` (git-ignored). Version used: 0.2.130. The build runs offline, so Trunk must already have its other helpers cached.
- The default (GNU) Rust toolchain.

## Connecting Claude

- The editor opens a local MCP address on start: `http://127.0.0.1:4340/mcp`. The window shows the address in use; if port 4340 is taken, the editor starts without it and says so.
- Connect Claude Code with: `claude mcp add --transport http <name> http://127.0.0.1:4340/mcp`
- A Claude that connects for the first time waits in the window until the person clicks "Allow".

## Folders

- `company/app`: the product. A Rust workspace with the engine, the desktop window, the Claude connection (`crates/claude`) and the interface (`ui/`).
- `company/`: specification, architecture, design, decisions, build reports and team notes.
- `highlight/`: older experiment, a best-of video made with custom code, used as the acceptance test.
- `saved/`: earlier versions of the demo and the approved design.
- `bridge/`: prototype of the server that connects Claude on the web to the app ([bridge/README.md](bridge/README.md)).

## Where the rules are

- [company/PRODUCT_DECISIONS.md](company/PRODUCT_DECISIONS.md): product rules, which take precedence over every other document.
- [company/DEVELOPMENT_RULES.md](company/DEVELOPMENT_RULES.md): how the team builds and tests.
- [company/ARCHITECTURE.md](company/ARCHITECTURE.md), [company/DESIGN.md](company/DESIGN.md) and [company/design/UX.md](company/design/UX.md): architecture, look and screens.

## Licence

Released under the GNU General Public License, version 3 or later; see [LICENSE](LICENSE). You may use, change and share it, and anything built on it must stay open source under the same licence.
