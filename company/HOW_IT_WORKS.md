# How the code works: a short tour

For a founder new to Rust. Read it top to bottom once. Then open the files named here. ARCHITECTURE.md has the full design.

## The idea in one paragraph

There is one program, the **engine**. It holds the open project and does all the work. The window is a web page, written in Rust and compiled to WebAssembly. The engine serves the page from `127.0.0.1`, and the page talks to it over plain HTTP and a web socket, in the window and in a normal browser alike. Every change to the project is a `Command`, applied by one function. The person's clicks, Claude's scripts and the command line all go through it. So there is one way to change things and one thing to test.

## Where things are (`company/app`)

```
crates/core       What a project is, and every edit. No files, threads or clocks: pure logic you can test.
crates/messages   The messages between page and engine (Request, Reply, Event).
crates/desk       The open project on disk: one lock, undo history, saving in the background, crash recovery.
crates/media      Everything that runs ffmpeg or Whisper: import, sound waves, small pictures, words, export.
crates/playback   The sound mixer (sound.rs) and drawn text (text.rs). Export and the player use the same code.
crates/engine     Puts the parts together and serves the page (server.rs). `editor-dev` is the dev server.
crates/desktop    The Tauri window, the tray, the Windows clipboard and dropped files.
crates/claude     Claude's side: the two tools search and execute, the MCP address, receipts. Private.
ui/simple         The simple window of this step (Rust in the browser, using Leptos).
ui/state, ui/kit  The page's shared state and its colours, buttons and icons.
ui/shell, panels, timeline, player   The full editor screen. On hold in this step.
```

Arrows only point down: `claude` needs `engine`, `engine` needs `media` and `desk`, and so on down to `core`. Nothing needs `claude`, so the open source editor builds without it.

## Follow one edit

1. Claude sends a script to `execute`. `crates/claude/src/mcp.rs` receives it, checks that this connection was allowed, and hands it to `door.rs`.
2. `door.rs` is the one door every script goes through (credits can be checked here later). It takes a **draft**, a copy of the project, and runs the script on it in a sandbox (`sandbox.rs`: QuickJS, no files, no clock, with time and memory limits). `edits.rs` turns `t.add(...)`, `t.zoom(...)` and the rest into `Command`s.
3. `desk.commit(draft)` in `crates/desk/src/lib.rs` swaps the draft in as **one undo step**. If the person changed something meanwhile, the script runs again on the new project, at most three times.
4. The saving thread appends one line to `steps.jsonl`. An open page hears `Event::Changed` and redraws.
5. `receipt.rs` writes down what was done and how many seconds of video were read, changed and exported, or that it failed.

## Follow one export

`t.export()` reaches `crates/media/src/export.rs`. For each frame, `core::layers_at` says which pictures to draw (clip, zoom, text, image). `render.rs` draws them. Sound comes from `playback::sound::mix`. ffmpeg decodes and encodes. The file is written under a temporary name and renamed at the end, so an older video is never overwritten. When it is done, `engine` adds it to `finished.json`, which is the window's list of finished videos.

## Rust you will meet

- `Result<T, Refused>`: a function that can fail returns either `Ok(value)` or `Err(refused)`. `Refused` has a fixed `code` for programs and a whole-sentence `message` for people. `?` after a call means "if this failed, return the failure now".
- `Option<T>`: a value that may be missing, `Some(x)` or `None`. We never call `unwrap()` outside tests, so a missing value never crashes the app.
- `Arc<T>`: a value shared between threads. `Mutex<T>`: only one thread at a time may touch it. The desk's lock is held only for work in memory.
- `&x` borrows a value without copying it. `.clone()` makes a copy.
- `match` lists every case of an `enum`. The compiler refuses to build when one is forgotten, which is why `Command` and `Request` are enums.
- `#[test]` marks a test. `cargo test -p editor-core` runs the tests of one crate.

## Commands you will use

```
cargo test -p editor-core                  tests of one part
cargo clippy --workspace --all-targets -- -D warnings
./build-page.sh --dist <folder>            builds the pages
cargo run -p editor-claude --bin editor-dev-claude -- --port 4330 --home <folder> --web <folder>
```

BUILD_REPORT.md has the full start-up steps and what works today.
