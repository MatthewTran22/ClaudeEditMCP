# Claude Video Editor

A desktop video editor, written in Rust (Tauri 2 and Leptos), that a person's own Claude operates through MCP. Claude gets two tools, `search` and `execute`. Videos never leave the computer.

## How it works

- You edit by hand on a timeline with lanes for video, images, titles, captions and sound, with undo and redo.
- Your own Claude, on any plan, connects through MCP and does the same work: it reads the words of a long recording, cuts, adds zooms, sounds, titles and captions, and exports.
- `search` finds what the editor can do. `execute` runs a small script against the open project, so many steps happen in one call and cost few tokens.
- Speech to text (Whisper) and rendering (ffmpeg) run on your computer. Claude cannot open files, run programs or permanently delete anything.

## Status

A working preview on Windows, not a released product. There is no installer, no accounts and no sign-in, and Claude reaches the app through a local MCP address only. Latest test results: [company/BUILD_REPORT.md](company/BUILD_REPORT.md).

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
- To build: the default (GNU) Rust toolchain, Trunk, wasm-bindgen, ffmpeg and ffprobe, and a Whisper `tools` folder.

## Build and run from source

These steps come from `company/app/crates/desktop/release.ps1`, `company/app/build-page.ps1` and the team notes. They have not been re-run for this README.

```powershell
cd company\app
# Builds the page and the program into a release folder (editor.exe, editor-do.exe, ffmpeg, sounds, tools)
.\crates\desktop\release.ps1 -Out <your release folder>
# The editor without the Claude connection:
.\crates\desktop\release.ps1 -Out <your release folder> -WithoutClaude
```

- `release.ps1` copies Whisper and its models from a `tools` folder (default `editor\tools`; override with `-Tools`) and `ffmpeg.exe` and `ffprobe.exe` from a folder set with `-FfmpegFolders` (default `C:\ProgramData\chocolatey\lib\ffmpeg\tools\ffmpeg\bin`). The Whisper tools are not in the repository, and how to obtain them is not documented.
- The page build uses Trunk offline and a `wasm-bindgen` binary in `company/app/.tools/bin`. Installing them is not documented beyond `build-page.ps1`.
- Set `CARGO_TARGET_DIR` to a short path outside any synced folder to avoid long-path errors. Build rules are in [company/DEVELOPMENT_RULES.md](company/DEVELOPMENT_RULES.md).
- Tests: `cargo test --workspace --no-fail-fast` from `company/app`.
- To connect Claude Code to a running editor: `claude mcp add --transport http <name> <address>`. The local address and key are not documented in one place.

## Folders

- `company/app`: the product. A Rust workspace with the engine, the desktop window, the Claude connection (`crates/claude`) and the interface (`ui/`). [company/HOW_IT_WORKS.md](company/HOW_IT_WORKS.md) is a short tour.
- `company/`: specification, architecture, design, decisions, build reports and team notes.
- `editor/`: older experiment, the first demo with nine Claude tools.
- `lab/`: older experiment, the demo with two tools.
- `highlight/`: older experiment, a best-of video made with custom code, used as the acceptance test.
- `saved/`: earlier versions of the demo and the approved design.
- `bridge/`: prototype of the server that connects Claude on the web to the app ([bridge/README.md](bridge/README.md)).
- `office/`: a local page the team uses to view ideas and progress.

## Where the rules are

- [company/PRODUCT_DECISIONS.md](company/PRODUCT_DECISIONS.md): product rules, which take precedence over every other document.
- [company/DEVELOPMENT_RULES.md](company/DEVELOPMENT_RULES.md): how the team builds and tests.
- [company/SPEC.md](company/SPEC.md), [company/ARCHITECTURE.md](company/ARCHITECTURE.md), [company/DESIGN.md](company/DESIGN.md) and [company/design/UX.md](company/design/UX.md): specification, architecture, look and screens.

## Licence

Released under the GNU General Public License, version 3 or later; see [LICENSE](LICENSE). You may use, change and share it, and anything built on it must stay open source under the same licence.
