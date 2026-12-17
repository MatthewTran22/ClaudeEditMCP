# Build report: the real editor, reel left and raw footage right (integrator, 17 December)

Five engineers built REEL.md in parallel: reel (core, desk, claude), player, timeline, left panels, right panels. I read the change against REEL.md and ARCHITECTURE.md, fixed what I found, put it together and ran it. Numbers were taken once, on this computer, under the 8-thread cap, with the founder using it.

## The window

`editor.exe` now opens the full editor, not the simple page (`EDITOR_PAGE=simple` still opens the old one; a test covers both). I did not open the window: the founder is at the screen. Everything below was checked on the same page in headless, muted Chrome.

Release folder: `C:\Users\yourl\AppData\Local\Temp\claude\s\298755144717\scratchpad\rel-editor` (384 s to build). To start the test program without a window, with its own home and ports:

```
rel-editor\editor-dev-claude.exe --port 4370 --project <a copy of the stream project> --home <own folder> --key int
```
with `EDITOR_CLAUDE_PORT=4371` for its MCP address. Then open `http://127.0.0.1:4370/?key=int` in a muted browser.

## Done when, point by point

1. **Full editor, like the mock.** Compared with editing, working, review and export.png at 1440x900, and with 1100x700. Matches: top bar, Claude slot, left tabs, preview with "Reel 1:31 / Raw 1:01:09 left", Details, edit tabs, tools, overview, ruler, lanes, stretches line, the raw part dashed after the reel, Claude's yellow tabs.
2. **The 2 h 31 min stream.** Release page shows the project 0.52 s after loading. A 6 s play moved the playhead 5.83 s with the video running muted (sound goes through the page's own mixer). Scroll and zoom smoothness was measured by the timeline engineer in a debug build (pan 16.7 ms a frame, zoom p95 24 ms with 1,000 clips), not again by me.
3. **By hand, no Claude.** New edit with "+", dragged the recording from Media onto the lanes (it became raw), dragged over 10 s of raw footage, pressed E, exported. The file: 1920x1080, video and sound 10.53 s, mean -16.4 dB (measured, not played).
4. **Three stretches through `execute`.** `t.stretch({minutes:30})`, words, `t.add` x3, `t.done`; a change (trim) and `t.good`; then `{minutes:30}` and `{to:"1:30:00"}`. Each time the open page showed the new clips by itself, stopped at the start of the new stretch. Reel 1:31, raw 1:30:00 to 2:31:09. **I drove this myself, not a fresh Claude**, and I read only parts of the words before choosing.

## What I changed

- **Watch kept no promise:** `t.done` says "stopped at the start of" the stretch, but the editor only switched edits. It now stops playing and seeks to the stretch's first clip (test).
- **Wrong layer:** `kit::placing` built commands, which the kit must not know about. It is `editor_ui_state::placing` now.
- **Drops did nothing:** the left panel could pick things up, but the timeline never took them. Now `Editor::put` serves both a click (playhead) and a drop (under the mouse). The left panel's own copies of add-file and add-sound are gone.
- **Built twice:** right's window frame and sliders now use the kit's `Window` and `SliderRow`; duplicate CSS removed.
- **Mock differences fixed:** a dashed outline around the picture (a stale rule); clips told apart by a dark line and pictures even when narrow; clip labels are their first words; edit tabs show length and "+"; Delete, Snap and Fit have words; a zoom slider; the overview shows the sound of the whole edit and "1 h 2 min" shown; ruler labels no longer collide where reel meets raw; the export window has Cancel and the main Export button.
- **"Do this stretch again"** added to the stretch menu (REEL.md). OWNERS.json and the ARCHITECTURE owners table follow the standing team.

Tests: `cargo test --workspace` 372 passed, 0 failed, 15 ignored, plus 73 in the UI crates after my last changes. Clippy clean natively and for wasm. `cargo fmt -p` on our crates only.

## Still different from the mock, or not built

- Export window: edit ticks instead of "This edit / All edits"; no expected file size.
- Details: no "Show in source"; the clip header says its length, not "1:16:31 to 1:16:45 in the file".
- On the picture: no handles, snapping lines or typing in place.
- Not built: volume line and fades on the canvas, moving items on other lanes, box select, undo keys on the timeline, keyboard shortcuts window, Settings.
- The job line "Getting videoplayback.mp4 ready, 50%" stays while thumbnails are made; pictures of the raw part fill in slowly.
- A stretch that gives no clips stays "kept"; the person cannot mark it good.
- The real Tauri window, real speaker sound and a fresh Claude were not tried.
