# Claude Video Editor

A desktop video editor, written in Rust (Tauri 2 and Leptos), that a person's own Claude operates through MCP. Claude gets two tools, `search` and `execute`. Videos never leave the computer.

## The idea

- You edit by hand as in any editor: timeline, lanes for video, images, titles, captions and sound, undo and redo.
- Your own Claude, on any plan, connects to the editor through MCP and does the same work for you: reads the words of a long recording, cuts, adds zooms, sounds, titles and captions, and exports.
- Claude has only two tools. `search` finds what the editor can do. `execute` runs a small script against the open project, so many steps happen in one call and cost few tokens.
- Speech to text (Whisper) and rendering (ffmpeg) run on your computer. Nothing is sent anywhere by the app itself, and Claude cannot open files, run programs or delete anything permanently.

## Status

A working preview on Windows. It is not a released product: there is no installer, no accounts and no sign-in, and Claude reaches the app through a local MCP address only.

What works (see [company/BUILD_REPORT.md](company/BUILD_REPORT.md) for the latest test results):
- Importing long recordings (tested on a 2.5 hour file and an 8.5 hour file) and playing them straight away.
- Words on request (Whisper), captions, trimming, splitting, moving, deleting, undo and redo.
- One timeline with the edited reel on the left and the raw footage on the right, and highlighting a stretch across all lanes to delete it.
- Claude's two tools over a local MCP address, with an Allow prompt for each new connection.
- Export.

Not built yet:
- Accounts, sign-in, payments, installers and updates.
- The hosted bridge that lets Claude on the web reach your computer (`bridge/` is a working prototype, not deployed).
- Applying effects to a highlighted stretch, and some polish noted in the build report ("Still different from the mock, or left").

## Requirements

- Windows 10 or 11.
- A strong PC. The target is an Nvidia RTX-class graphics card, as used by streamers and video makers.
- To build from source: the default (GNU) Rust toolchain, Trunk, wasm-bindgen, ffmpeg and ffprobe, and the Whisper tools folder described below.

## Build and run from source

These steps come from `company/app/crates/desktop/release.ps1`, `company/app/build-page.ps1` and the team notes. They have not been re-run for this README, so treat them as a guide.

```powershell
cd company\app
# Builds the page, the program and a release folder (editor.exe, editor-do.exe, ffmpeg, sounds, tools)
.\crates\desktop\release.ps1 -Out <your release folder>
# The open source editor without the Claude connection:
.\crates\desktop\release.ps1 -Out <your release folder> -WithoutClaude
```

Notes:
- `release.ps1` expects a `tools` folder (Whisper and its models), by default at `editor\tools` in this repository, and a folder holding `ffmpeg.exe` and `ffprobe.exe` (default `C:\ProgramData\chocolatey\lib\ffmpeg\tools\ffmpeg\bin`; pass `-Tools` and `-FfmpegFolders` to change them). The Whisper tools are not in the repository: how to obtain them is not documented, so this could not be confirmed.
- The build uses Trunk in offline mode and a `wasm-bindgen` binary in `company/app/.tools/bin`; how to install these is described in `build-page.ps1` only briefly.
- Set `CARGO_TARGET_DIR` to a short path outside any synced folder to avoid long-path problems. Team rule: one build at a time, at most 4 jobs (`-j 4`).
- Tests: `cargo test --workspace --no-fail-fast` from `company/app`.
- To connect Claude Code to a running editor, use `claude mcp add --transport http <name> <address>`; the exact local address and key are not documented in one place, so this could not be confirmed.

## Folder map

| Folder | What it is |
|---|---|
| `company/app` | The product: Rust workspace with the engine, the desktop window, the Claude connection (`crates/claude`) and the user interface (`ui/`). [company/HOW_IT_WORKS.md](company/HOW_IT_WORKS.md) is a short tour. |
| `company/` | Specification, architecture, design, decisions, build reports and team notes. |
| `editor/` | Older experiment: the first demo, with nine Claude tools. |
| `lab/` | Older experiment: the demo with two tools (`search`, `execute`). |
| `highlight/` | Older experiment: a best-of video made with custom code, used as the acceptance test. |
| `saved/` | Saved earlier versions (demo and the approved design). |
| `bridge/` | Prototype of the server that connects Claude on the web to the app. See [bridge/README.md](bridge/README.md). |
| `office/` | A small local page used by the team to view ideas and progress. |

## Where the rules live

- [company/PRODUCT_DECISIONS.md](company/PRODUCT_DECISIONS.md): the product rules. It takes precedence over every other document.
- [company/SPEC.md](company/SPEC.md): the product specification.
- [company/ARCHITECTURE.md](company/ARCHITECTURE.md): how it is built.
- [company/DESIGN.md](company/DESIGN.md) and [company/design/UX.md](company/design/UX.md): the look and the screens.

## Licence

Released under the GNU General Public License, version 3 or later; see [LICENSE](LICENSE). You may use, change and share it, and anything built on it must stay open source under the same licence.
