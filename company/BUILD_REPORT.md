# Build report: the testers' bugs, last round (integrator, 17 December)

Two testers, one by hand and one with Claude, sent 19 bugs. Each was made to happen on a copy of the stream project, fixed at its cause, and given a test where one can catch it. The earlier report is in git history.

Release folder: `C:\Users\yourl\AppData\Local\Temp\claude\s\298755144717\scratchpad\rel-editor` (fresh). Pictures of the five mock states, and 1100x700: `...\scratchpad\editor\final`. Checked in headless, muted Edge; no sound was played.

## Fixed

- **Space, J, K, L** now play, pause and shuttle (J/L double the speed, K stops). Space never presses the button that has the focus, so a focused Effects tile no longer adds a stray effect. Checked: Space played 1.4 s, L L ran at 2x, J went back.
- **Ctrl+Z, Ctrl+Shift+Z / Ctrl+Y, Ctrl+E** work in the full editor (top bar).
- **Zoom jumped** after undo or adding to the reel: zoomed in, the raw footage was still squeezed, so the seconds in view changed with the reel. Now closer than Fit both are at the same scale (REEL.md), and a zoom keeps the moment under the mouse. This also fixes the uneven ruler over the raw part.
- **"Getting videoplayback.mp4 ready, 50%" forever**: asking for a sheet of small pictures past the end made all of them again, deleting them first. That was also the black thumbnail and the gaps.
- **Words failed on a music .wav**: a sound file now says "No words" quietly; the reason and how to try again are on hover.
- **Effects** have their name ("Slow push in 1.25x") on the lane and in Details, with Amount, Comes in, Goes out or Strength. Short texts and effects are named beside them, as in the mock.
- **Pictures on Overlay** show their small picture; Details has Size, Across, Down, Turn, See-through.
- **Export window**: This edit / All edits, the full folder path, length at the foot, darker shade, and it stays open to show progress and "ready" with Show in folder.
- **t.good** now keeps what Claude did, so only the newest clips stay marked.
- **leave_out** cuts lines with nothing said between them as one: the testers' case gives 2 pieces, no empty ones.
- **t.add**: "maybe $500" finds "maybe$500"; an end found far away gets a warning.
- **Raw label 2:31:10** now 2:31:09. **project() said the window was closed** while a browser page listened. An empty edit's ruler counts across a minute.

## Not bugs

- First clip named by its file: the mock does the same.
- Clicking a clip does not move the playhead: UX.md 7.3 says it stays.

## Still different from the mock, or left

- Text added from the Text tab or by Claude is thin, with an outline but no shadow; the mock's is bold. Changing the look touches export, so it waits.
- No expected file size: the encoder picks its own rate, so a number would be a guess.
- At 1100x700, with the stretches line, the lowest lane needs a scroll.
- Picture position is two sliders, not the mock's X and Y fields; no Movement section.
- No test for the folder made absolute (a relative folder in a test would land in the source tree).

Tests: `cargo test --workspace` 386 passed, 0 failed, 15 ignored. Clippy clean natively and for wasm.

## 17 Dec 2026: three branches merged (integrator)

Merged into editor-reel: timeline (0bb41be), core (631114a), right panels (b4922cb). One conflict, in `crates/claude/src/lib.rs` (two `mod` lines for tests); both kept. door.rs and host.rs merged on their own.

- Tests, main checkout: `cargo test --workspace --no-fail-fast` 418 passed, 0 failed, 15 ignored. The 7 worktree failures did not happen here (sounds and tools present). Clippy native (`--workspace --all-targets`) and wasm32 on the ui crates: no warnings.
- Release build offline (`release.ps1`, trunk --offline, nothing downloaded): scratchpad `rel-3`.
- Checked in headless muted Chrome with real mouse and key events, on a copy of the qa project and a fresh home: one caption chosen per click at Fit and zoomed in, Delete hides it, Ctrl+Z brings it back; Text, Effects and Overlay are blocks; empty Sound effects lane shows its hint; the Allow question is a modal in the middle, Space, Enter, Esc and "Don't allow" all refuse (nothing changed), a real click on Allow runs the waiting call; search("look") finds t.look, project() shows how to open an edit, t.look("0:30") gives a picture, with the overlay file renamed it still gives a picture and one line names the missing picture (file name only, no folder, no program text); `edit("t1")` error names timeline.
- Found and fixed: the "open an edit" hint said `t = timeline("t1")`, which fails in the sandbox (`t is not defined`). Now `const t = timeline("t1")` in project(), the tool description, search and the error text.
- Still open: why a fresh client was once allowed in the founder's real window is not reproduced (never in the hidden check); Space and Enter on "Don't allow" both refuse by design.

## 17 Dec 2026: player-import merged and seen in a page (integrator)

Merged `player-import` (dfee43b) into editor-reel without conflicts (2b0af49). Tests in the main checkout: 426 passed, 0 failed, 15 ignored; clippy native and wasm32 clean. Release: scratchpad `rel-4`. Checked in headless muted Chrome with `rel-4/editor-dev-claude.exe`, fresh homes (scratchpad `editor/rel4-check`, logs and screenshots kept).

- 2.5 h file (Add files, raw footage): picture 1.3 s after a click, plays, ready in 12.5 s (warm file cache), progress changed every 1 to 3 s, no whisper process.
- "Get all the words" (2.5 h file): whisper started only then; first words visible after about 15 s, 10% at 46 s with time left shown. (This was a whole-file ask; the founder's later rule is: never.)
- Claude `words("m2", 0, 1800)`: wait message ("Getting the words ... 20%, about 58 s left. Call again.", it arrives as a failed script), words after 80 s; only 0:00-30:00 heard; `find` says which part has no words; whisper idle afterwards.
- Captions on with words missing: export window warns with a "Get the words" button; `check()` gives the NoWords warning.
- Old project (qa/proj, whole words): opens with words and captions, tools work, words file unchanged, no whisper.
- 8 h 35 min, 12.6 GB file (`Videos\vods\xqcTest.mp4`; the xQc-...-v2956082200 name does not exist, same size): picture and Play after 5.5 s, pictures done 61.8 s, all ready 92 s, no whisper from the app during import; words 0:00-30:00 after 136.6 s; cache 957 MB (16 kHz sound of the whole file), words 8 MB. Timeline Fit, 8 zooms and 40 pans ran at 16.7 ms per frame; a deep Ctrl+wheel zoom had 7 of 79 frames over 50 ms (worst 167 ms).
- The founder's black screen did NOT reproduce here: at 0:05, 2:00, 5:00 and 8:30 the picture shows (mean brightness 36 to 135, not black), Play moves the playhead and `currentTime` by about 4.3 s, `video.error` null, readyState 4, networkState 1, every Range request 206 with a right Content-Range in under 30 ms. The file is H.264 Main 1280x720 59.94 fps. So it is likely the real window (WebView2), not the server or the file.
- Open: the Words tab "This edit" has no button for an edit with only raw footage; thumbs/91 asks for one sheet too many (404, harmless); a words ask is reported as a failed script.

## 17 Dec 2026: player-play merged and seen in a page (integrator)

Merged `player-play` (f2b2a5d) without conflicts. Tests: 433 passed, 0 failed, 15 ignored; clippy native and wasm clean. Release: scratchpad `rel-5`. Page checks in headless muted Chrome, one window, engines stopped child by child afterwards (scratchpad `editor/rel5-check`).
- Empty reel: the stage says "The reel is empty. Press Play to watch the recording, or click it in the timeline."; Play (no timeline click) on the 8 h 35 min file played: picture not black (mean 134), `currentTime` 4.6 s after 5 s, no console error, no "expected context of type Editor"; engine `plays` is Original once the file is ready.
- Memory setting: with `EDITOR_MEMORY_MB=400` one sheet ffmpeg at a time, without it 6 (2.5 h file, 10 ffmpeg in all with the sound pass).
- One whisper: 0:00-5:00 asked on the big file, then a second engine asked for words on a small project: only one whisper-cli at any sample (0.4 s), the second's whisper began only after the first ended.
- Regression: one caption per click at Fit and zoomed, Delete and Undo; Allow modal, Space/Enter/Esc/Don't allow refuse, real click on Allow runs.
- Peak of my processes: working set 1.86 GB (import of the big file: engine, Chrome, ffmpeg), private 1.9 GB; with two engines, whisper and Chrome 1.78 GB working set, 3.26 GB private.

## 17 Dec 2026: bridge slice C0 merged and tried through MCP (integrator)

Merged branch `worktree-agent-a69e8ad49ed7d0b0e` (850e70d) without conflicts. Tests: 453 passed on the first run with 2 failures in `editor-media --test real` (`a_new_file_gets_its_wave_pictures_and_status`, `stopping_ends_every_program_we_started`: "editor.exe" counted as a child of the test, a process-id clash with other agents' programs), then 1 other failure on a rerun (`missing_files_are_noticed...`: Windows "file in use" while deleting a test file); the same suite passed 9 of 9 on a third run. These are environment flakes under load, nothing in crates/claude. Clippy native and wasm clean. Release: scratchpad `rel-6`. Tried through MCP on a copy of qa/proj (words already there, no Whisper run), allowed by a real click.
- guide("story") (1,914 characters): no fixed length (shorter than the recording, never over 2 hours), whole recording understood first, export only when asked; guide("creative"): real chat only, imported pictures used like any other, a fill about every 30 s.
- Sizes for the 2.5 h recording: `outline(m,{story:true})` 3,041 characters (16 lines); `skim(m,0,3600)` 5,233; `skim(m,0,9069)` 13,538; words() is text.
- `t.story({...})` saves and reads back; the answer says to tell the person in five lines and stop; a length of 2:10:00 or 3:00:00 is refused ("never over 2 hours"). "Longer than the recording" was not tried here (no short recording in this project; the unit test does).
- t.add with a time: "to moved to 20:56.6, end of sentence", "from moved to 19:58.5" ({exact:true} keeps times); trim to a phrase far away is refused (words_not_found); remove_edit puts an edit in the bin and restore("t62") brings it back.
- Export of a 12 s edit: 640x360 like the footage (the old 1080p export of an earlier build stays 1920x1080), 1.5 MB. A 2:38 and a 19 min export finished in under 3 s, so no running export could be stopped; stop() then says "already over". The Cancelled path is only seen in the unit test.
- Empty reel: Play plays the recording (currentTime 0.8 to 4.8 s, picture not black), no console error; caption click picks one.

## 17 Dec 2026: characters and memory merged, seen in a page (integrator)

Merged core 1ac1fe8, bridge 61ddcb0 (with player-p2) and memory 3305f15. Conflicts only in the third: `ui/player/src/lib.rs`, `scene.rs`, `team/player.md`; kept both (the player's split-cell boxes `windows`, and the memory work's `moving`, `warm`, `drop_spares`, windows and one spare video). Joins: `upcoming_clips` reads the library (`layers_at_in`), `bigproject.rs` fills the new `inside` and `figures` fields. Tests (whole workspace): 572 passed, 0 failed, 17 ignored; clippy native and wasm clean apart from 2 test-only warnings from the memory branch (`media/tests/windows.rs:109`, `ui/player/src/pure.rs:413`). Release: scratchpad `rel-8`.
- Scene through MCP (Nervy, left_right split, character in the right cell, scared, shake and sweat, bubble, walk across the frame, an exclaim prop): the character sits in the right cell, shakes (two shots 100 ms apart differ), the bubble is a rounded white shape with "not the database..." inside and its tail to the head; the walk is mid-frame at 0:21.9; `t.look` and the exported frame at 11 s match the page.
- `look(t, ["0:11"], {grid:true})` returns a picture. 20 s and 1 min of Play: no console errors; stage frame time 0.4 to 2.4 ms average, 3.3 ms worst.
- Memory (this 2.5 h project, headless Chrome): engine 33 to 42 MB; biggest page process 194 MB idle, 250 MB after 1 minute of play; 1 video element idle, 2 while playing; 0 ffmpeg.
- Raw footage plays at 3 places; long files open in 150 s windows (`/media/2/window/N`, one every 120 s). Playing across the boundary at 2:00:00 (window 59 to 60): no stall over 250 ms at 40 ms sampling, no black frame, no error.
- Export of the reel with the scene: 640x360, same as the footage.

## 17 Dec 2026: animation merged and seen moving in a page (integrator)

Merged core 72d04bb (animation), one-edit 5064ed5 (no edit tabs, Titles lane) and bridge 8f9d92b (t.animate, t.push, t.animations), all without conflicts. `cargo check --workspace --tests` clean; editor-core, editor-ui-player, editor-ui-timeline: 231 passed, 0 failed. Release: scratchpad `rel-9` (rebuilt once after the bridge merge). Timings: merges 9 s; check 1.5 min; tests 2.6 min; first release build 5 min (another engineer was compiling), rebuild after the bridge merge 6 min; page checks about 4 min each.
- A left_right split with a Divide animation (made first with the raw core command, then with the real `t.push(s.id, {beats:[[8,0.6],[9,0.7],[10,0.8],[12,1.0]], ease:"resist", over:0.5, brace:c.item})`) moves in the page while it plays: the line goes 731 to 802 to 872 to 943 to the edge (x of 1085), each push overshoots a few pixels and settles; the bot is squeezed to nothing; the cropped video keeps its shape. No player fix was needed. 0 console errors. `t.look` mid-push shows the line between old and new place; exported frames match: line at 0.700 (9.6 s), 0.800 (11 s), 0.544 (mid-push at 8.25 s), gone at 13 s. The export of the whole 19 min reel with the animation took 132 s.
- No edit tabs in the page; `timeline()` gave the edit the page shows ("Reel").
- Contact sheet of the first and last push: scratchpad `editor/rel9-check/push-sheet.png`.

## 18 Dec 2026: seamless playback and highlight-a-stretch merged and seen in a page (integrator)

Merged `player-seamless` (e005fe8) and `timeline-range` (862c60a) into editor-reel: merge commits c3f8e4b and 5aa2e91. One conflict, in `ui/player/src/lib.rs`: the branch before had `warm`/`upcoming_clips` (ask the engine early for the windows of a long file), player-seamless deleted them (no windows any more); kept the deletion, dropped the leftover `scene::warm` call. timeline-range merged without conflicts.
- `cargo check --workspace --tests` clean. Full suite `cargo test --workspace --no-fail-fast`: 624 passed, 1 failed, 17 ignored; the one failure was the known timing test `editor-claude tests::one_script_cannot_make_thousands_of_edits_or_changes` ("too_slow", the machine was busy); it passed on a rerun alone. The `editor-media --test real` tests did not fail this time. Clippy native `--workspace --all-targets`: 2 test-only warnings (`ui/player/src/pure.rs:395` constant assertion, `crates/media/tests/flat.rs:153` `map_or`), nothing in product code; wasm clippy for the seven ui crates clean.
- Release: scratchpad `rel-10` (editor.exe built 13:22, 5 min for page and programs after `touch crates/*/src/lib.rs`).
- Page (headless Chrome, muted, own engine on port 4431, MCP 4430, a fresh home; the founder's rel-9 on 4350 not touched). Small project (a.mp4 twice, 2 titles, music, one sound effect): a drag on empty overlay space from 0:10 to 0:16 draws a band over every lane with "0:09.9 - 0:15.9 (6.0 s)" on the ruler; Backspace took the 6 s out of Main (clip cut in two, total 1200 to 1020 frames), shortened the title and the music, removed the sound effect, moved the second title up 720 to 540, and the playhead went to the join; one Undo restored every number. A plain click still moved the playhead (0:03.30); dragging a Main clip still reordered it (one undo restores); Alt+drag over a clip made a highlight and moved nothing; Shift+drag on the ruler made a highlight (deleting it took 200 frames out, one undo restored) and a plain drag on the ruler still scrubbed. Pictures: scratchpad `editor/rel10-check` a0-before, a1-plain-click, a1b-clip-drag, a2-highlight-held, a3-highlight, a4-after-delete, a5-after-undo, b2-alt-drag-highlight, b3-ruler-scrub, b4-shift-ruler-highlight, b5-shift-range-deleted (.png). Small things seen: the ruler's "from - to (length)" label overlaps a ruler tick label and the playhead's time when the band starts near the playhead (cosmetic); a highlight starting at a pixel can be one frame off (299 not 300) because a pixel is 0.9 frame at Fit.
- Split with a Divide push (`t.split` left_right, `t.push` beats 8, 9, 10, 12 s) still draws moving in the preview: divider x 731 (6 s), 738 (8.2 s), 833 (9.3 s), 943 (10.6 s), gone at 13 s. No edit tabs, no "edit tabs" element; lanes Titles, Overlay, Effects, Main, Music, Sound effects.
- Seamless playback, `memcheck/boundary-test.js` on a project made by `editor-bigproject --like-a-real-edit` (the 2.5 h recording, play copy and whole sound made by the engine in under 30 s): raw footage across 10 marks of 2 minutes: worst freeze 0 ms, 0 waits at all 10; 10 jumps to unseen places: median 153 ms (limit 250), worst 186; sound after 10 jumps: sound within 5 to 130 ms of the picture, slowest sound request 28 ms, none silent; reel of 12 clips each crossing a mark (made with `t.add(... first:true)` in the one edit, since a second edit is refused now): worst freeze 17 ms (one frame), 0 waits. The test now takes `RULER_Y` (612 in a 1600x900 window of the one-edit screen) and `VIEW_W`/`VIEW_H`; the old fixed 546 clicks the wrong row.
- Not verified: sound actually heard (muted, never played); the real WebView2 window (checked in Chrome); highlight drag past the edge of the view (known open); undo of the highlight made elsewhere; the Claude tools do not know `DeleteRange`; the 12 GB play copy size the engineer quoted was not seen (this file's play copy is 498 MB).
- Timings: merges 1 min; check 1 min; full test suite about 19 min; clippy 3.5 min; release 5 min; small-project page checks about 25 min (including a first wrong guess at where Titles can be dragged: items do not drag, only clips); boundary test 8 min (raw, jumps, sound) plus 6 min (reel).
