# Build report: the MCP step (integrator, 17 December)

All numbers below were taken on this computer under the 8-thread cap, with other agents building at the same time. Each was measured once.

## The big gap first

- **The PASS TEST has not been run.** It needs a fresh Claude using only search and execute. I could not start one, so I did the whole job myself through `execute` (see below). That proves the commands work. It does not prove that a fresh Claude finds its way with them.
- **Real Whisper has never run.** The model `turbo.bin` is not on this computer, and we may not download it. `editor/tools/models` holds only `vad.bin`. The founder must put `turbo.bin` there. Until then:
  - The app tells Claude and the person plainly: "The speech model is missing. Put turbo.bin ... at ...".
  - For my job I put the demo's words into the project with the test-only `seed_words` program. Those words come from the demo, not from our Whisper step.
  - I could not read the exported sound back with Whisper. I checked it with ffmpeg's loudness meter instead.

## How to start it

Build folder: `app/.cargo/config.toml` already builds into `C:/Users/yourl/AppData/Local/Temp/edbuild` with 4 jobs. Use the default gnu toolchain.

**Development server** (no window; open the address in any browser):
```
cd company/app
./build-page.sh --release --dist C:/somewhere/web          # both pages, about 50 s
cargo build --release -p editor-claude --bin editor-dev-claude --bin editor-do
EDITOR_CLAUDE_PORT=4345 editor-dev-claude --port 4344 --home <folder> --project <folder> --web C:/somewhere/web
```
- It prints its addresses and process id. The simple window is at `http://127.0.0.1:4344/simple/?key=dev`.
- Claude's MCP address is `http://127.0.0.1:4345/mcp`. The default port is 4340.
- From a shell: `EDITOR_HOME=<home> editor-do run script.js`, and `editor-do search <words>`.
- Stop it by its process id.

**The real program**:
```
powershell -File crates/desktop/release.ps1 -Out C:\somewhere\editor-release   # about 1 min 45 s
```
This makes `editor.exe` (with Claude built in), `editor-do.exe`, `WebView2Loader.dll`, `web/`, `sounds/`, `tools/`, `ffmpeg.exe` and `ffprobe.exe`. Run `editor.exe` from that folder. Add `-WithoutClaude` for the open source build.

**Checks** (all pass now):
```
cargo fmt --all -- --check                       # app crates clean (see note on bridge below)
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --target wasm32-unknown-unknown -p editor-ui -p editor-ui-simple ... -- -D warnings
cargo test --workspace --exclude editor-media --exclude editor-ui*   # 123 passed, 6 ignored
cargo test --release -p editor-media                                # 35 passed (debug draws 10x slower)
EDITOR_WEB=<web> EDITOR_REQUIRE_BROWSER=1 cargo test -p editor-engine --test browser -- --test-threads=1   # 2 passed, real headless Edge
```

## A whole job through execute, on the 2 h 31 min stream

I used the release dev server, a fresh project and home in Temp, and ports 4344 and 4345. Everything after the import went through `execute`, from `editor-do`:

1. **Import** of the stream through the API took 0.29 s. The sound pass was done in under 20 s. A picture (`badge.png`) was added the same way, as the person would.
2. **Reading.** `project()` showed the stream, the picture and the words. `outline("m2",{step:600})` gave one line per 10 minutes. `find()` checked 8 phrases. `words()` read 5 stretches of 40 s.
3. **Building, in one script.** Five `t.add` calls from across the stream (40:00, 1:10:00, 1:30:00, 1:49:49, 2:20:00), each from a first sentence to a last one. Gentle pause shortening took 4 pauses (3.2 s) out of the first moment. The result was 2:43 and 9 pieces, as one undo step.
4. **Effects, in one script:**
   - a reframe alternating on the 5 pieces of moment 1;
   - 3 zooms: a snap zoom at "Wait!", a slow push-in, and a 0.5 s push;
   - 3 labels with pop in and fade out;
   - 3 library sounds (record_scratch, ba_dum_tss, cockpit_alarm) with the talking turned down;
   - a blurred cover over the stream's own captions, and our own bold captions.
   One `t.place` failed with a clear `words_found_twice` message. The script caught it and the rest went in. The next script placed the picture with `which:1`.
5. **Check.** `t.check()` gave what will be heard, with "/" at each cut, the length, and one warning: 2 joins of the same shot with the same framing, with the fix to use. After `t.reframe(["c15"])` it said "warnings: none".
6. **Undo, redo and remove.** A script added a test label. `Undo` from the API took the whole script back as one step, and `Redo` restored it. `t.remove("i31")` then moved the label to the bin.
7. **Export.** `t.export({name:"Highlights"})` made `exports/Highlights.mp4`:
   - 163.57 s, 640x360, 30 fps, 4,907 frames, h264 and aac;
   - 37 s from start to finish, about 4.4 times real time;
   - -14.0 LUFS, true peak -0.9 dBFS, LRA 3.6 LU;
   - it appears in the finished list (`Request::Finished`), and the receipt recorded 163.6 s exported.
8. **Frames.** I looked at 8 stills of the export:
   - The label shows on the first moment.
   - The zoom is visible at 52 and 54 s.
   - The picture slides in at the top right at 137 s.
   - The blurred band and our captions are there.
9. **MCP over HTTP.** `initialize` and `tools/list` on `127.0.0.1:4345/mcp` return exactly `execute` and `search`.

**What the frames showed that is not right yet:**
- The stream's own captions sometimes sit higher than the cover box, at about 126 s, and show above it. The box was my choice, but `check` does not warn about it.
- My first label sits over a donation pop-up. `check` does not warn about text over other things in the picture.
- I did not listen to the export, and Whisper could not read it back. Its sound is checked only by loudness numbers.

## The real program

- It started with the title "TEST, not the app". Its window was up 259 ms after start.
- `editor-do` answered "window: open". After the window was closed it answered "window: closed (working from the tray)", and the app kept working.
- I stopped it by its process id. It left no child processes.
- I did not see the tray icon or its menu. I could not click it, so Quit and reopening from the tray are untested.
- An "editor.exe - Entry Point Not Found" dialog is open on the desktop. It is not from this run. It belongs to an older `editor.exe` (process 34004, started 16 December at 21:23 from another agent's scratch folder), which I did not start and left alone.
- Single-instance is off for windows titled TEST, so I could not test "a second copy brings the first window back" here. The desktop engineer tested it without the TEST title.

## What I changed as integrator

- **Formatting.** I ran `cargo fmt` on the app crates only. `cargo fmt --all --check` still lists files in `../bridge` (protocol and helper are path dependencies). They are outside the app, and I did not touch them.
- **Clippy, about 30 fixes:**
  - counted loops now use `enumerate`;
  - `as_chunks` replaces `chunks_exact(N)`;
  - three type aliases (`GainMemory`, `PassPart`, `BeforeCommit`);
  - `&Path` and `&mut [Word]` parameters;
  - one redundant `let`;
  - auto-fixed lints.
- **Bug fixed: Whisper was run on library sounds.** Sounds from the app's library were queued for Whisper. Without the model, the window showed the failure message instead of their names, and `project()` showed "words: FAILED" for each one. Library sounds now count as having no speech (`media/src/work.rs` `is_library_sound`, `hear.rs`, `claude/src/host.rs`).

## Speeds (release, under the cap, measured once)

| What | Time |
|---|---|
| Dev server up, with the 2.5 h project | 0.63 s |
| Import of the 2 h 31 min stream (probe and add) | 0.29 s |
| Sound pass of the stream (wave and loudness) | under 20 s (media engineer: 11.5 s) |
| One script (build of 5 moments, effects, or check) | 50 to 65 ms round trip |
| Export of 2:43 at 640x360 | 37 s (4.4x real time) |
| Release window shown | 0.26 s (empty project) |
| Pages build / release folder | 49 s / 1 min 45 s |

From the engineers' reports, not re-measured: reopening the 2.5 h project in the app takes 1.04 to 1.95 s, and one cut among 1,000 clips 0.23 ms.

## Does not work, or not built

- The PASS TEST with a fresh Claude, and real Whisper (both above).
- **wgpu drawing is not built.** Export draws on the processor and is slower at 1080p (1.8x real time).
- **The on-screen player, timeline and full editor page are on hold**, by design for this step. The simple window is what ships.
- **The tray menu, Quit, the questions on close during an export, and real drag from Explorer** were never seen or clicked.
- **Claude cannot find a face** or burnt-in captions by itself. It must look at a still and give the point or box.
- **`look()` pictures** are only shown over MCP. `editor-do` says they were made but does not show them. I did not check them over MCP.
- **Small things:**
  - The simple window's Claude line said "0 s changed" after many changes.
  - MCP `serverInfo` names itself "rmcp".
  - Finished-video paths mix `/` and `\`.
- **The bridge connection** has no TLS and was tested only against a pretend bridge.
- **Nobody has listened** to any export.
