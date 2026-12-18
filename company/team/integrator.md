# Integrator: notes

## Job
Merge the engineers' branches into editor-reel, test, build a release, check it in a hidden page, fix what fails, commit. No push.

## How (17 Dec 2026)
- Order of merges matters little; conflicts so far are two `mod` lines in `crates/claude/src/lib.rs` (keep both).
- Always: `CARGO_NET_OFFLINE=true`, `TRUNK_OFFLINE=true`, `CARGO_TARGET_DIR=C:/Users/yourl/AppData/Local/Temp/edbuild`, `-j 4`, one build at a time. `build-page.ps1` already passes `trunk --offline`; wasm-bindgen lives in `app/.tools/bin`.
- Tests in the main checkout: `cargo test --workspace --no-fail-fast` (ui crates are workspace members): 418 passed, 0 failed, 15 ignored. Clippy: `--workspace --all-targets`, and `--target wasm32-unknown-unknown -p editor-ui-kit -p editor-ui-state -p editor-ui-timeline -p editor-ui-player -p editor-ui-panels -p editor-ui-simple -p editor-ui` (the shell crate is `editor-ui`).
- Release: scratchpad `int-release.ps1` calls `crates/desktop/release.ps1 -Out <new folder> -Tools <old release>\tools`. The build rewrites `crates/desktop/gen/schemas/*.json` only when they differ; check `git status` and never commit them.
- Page check: scratchpad `editor/rel3-check` (tc.py, h.py, mcp2.py, c1.py, c3.py, c4.py). Server `editor-dev-claude.exe --project <copy> --home <fresh> --port P --key dev` with `EDITOR_CLAUDE_PORT` for MCP; headless Chrome `--headless=new --mute-audio`; CDP mouse and key events.

## Traps
- MCP `execute` code is strict: `t = timeline(...)` fails; use `const t`.
- `mcp.call(name, args)` takes a dict: `{"query": ...}` or `{"code": ...}`.
- A client that gets "Don't allow" is forgotten, so each key test needs a new client name.
- Space and Enter land on "Don't allow" (first focus) and refuse; Esc refuses. Only a click on Allow allows.
- Someone else may edit `FOUNDER_CHANGES.md` or add files (IMPORT_SPEED.md) while you work: commit only your own files.
- Stop only the processes you started (by pid); other editor-dev-claude and chrome processes belong to others.

## Open
- The first-connection mystery in the founder's real window is not reproduced here.
- Screenshots are in `editor/rel3-check`: allow-modal.png, captions-fit.png, lanes.png.

## Added 17 Dec (player-import round)
- Strict resource rules: at most one whisper at a time, only a 30-minute ask on the 2.5 h file; never "Get all the words"; check free memory (6 GB) and `whisper-cli` processes before heavy steps; stop my server and Chrome by pid between checks. Leftover `whisper-cli.exe` from other agents (rel-next) are not mine.
- Add files = `{"Import": {"paths": [...], "to": {"Smart": {"timeline": 1}}}}` (long video becomes raw footage on Main). The page's API needs the cookie `editor_<port>=dev` and the Origin of the page; status (jobs, words_heard) is in `Everything`.
- Scripts in `editor/rel4-check`: mon.py (monitor), c6a.py (import timing), rawclick.py (click raw footage, Play, Range log), c2/c3b/c5/c6c/c6d.py.

## Added 18 Dec (merge of player-seamless and timeline-range)
- The player-seamless branch does not descend from the latest editor-reel; the conflict was the warm/upcoming_clips code the branch deleted. Keep deletions of that kind and check `scene::warm` has no callers.
- Page checks for the highlight: scratchpad `editor/rel10-check` (start.py, a.py, imp.py, cross.py; ports 4431 page, 4430 MCP, 4432 Chrome). Lane y from `h.vw` (lane names text, overlay, effects, main, music, sfx). Items do not drag; only Main clips do. `tc.undo` undoes Claude's setup step if your own action did nothing: take a snapshot before and compare.
- Boundary test: make the project with `edbuild/release/editor-bigproject.exe <folder> C:/Users/yourl/Downloads/videoplayback.mp4 --like-a-real-edit` (build it with `cargo build --release -p editor-engine --bin editor-bigproject`), engine on it, `node nav.js` (opens the tab with the probe injected), then `RULER_Y=612 VIEW_W=1600 VIEW_H=900 ENGINE_PORT=.. EDGE_PORT=.. MEMTEST_DIR=.. node boundary-test.js raw|jumps|audio|reel`. There is no "Cross" edit any more (one edit only): add 12 clips of 30 s that cross 2-minute marks with `t.add('m2',{from:120*k+105,to:120*k+135,exact:true,first:true})` in reverse order. Chrome stands in for Edge; fine.
- `mem.snapshot()` / `eng.stop_named` list and kill my own tree by pid; the founder's editor.exe (4350) and other agents' ffmpeg/node/chrome show in tasklist, leave them.
