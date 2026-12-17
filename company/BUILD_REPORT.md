# Build report: the MCP step after the second bug round (integrator, 17 December)

All numbers were taken on this computer under the 8-thread cap, with others building at the same time. Each was measured once.

## The big gaps first

- **The PASS TEST has still not been run.** It needs a fresh Claude using only search and execute. I could not start one. I did the whole job again myself through `execute` (below). That shows the commands work. It does not show that a fresh Claude finds its way with them.
- **Real Whisper has never run on a fresh project.** `editor/tools/models` still holds only `vad.bin`, with no `turbo.bin`. So a fresh project has no words, and **a fresh Claude cannot do the pass test on this computer yet.** For my job I copied in words that were seeded earlier from the demo (test only).
- **Whisper would be slow even with the model.** `editor/tools/whisper` has the CUDA runtime DLLs but no `ggml-cuda.dll`, so Whisper runs on the processor only. The media engineer measured that the 2.5 h stream would take well over an hour this way. With `ggml-cuda.dll` (another scratch copy has it), encoding was over 100 times faster. **The founder must put `ggml-cuda.dll` beside `whisper-cli` in the tools folder.** That is the founder's folder, so nobody touched it.

## What changed in this round

**The engineers' fixes, as they reported them.** I did not re-check each one by hand, but all their tests pass.
- **media:**
  - Whisper on the processor alone gets `-t N -bs 1 -bo 1`, and parts are sized from the measured speed, so the percentage moves about once a minute.
  - JPEG stills export again. `-ss 0` before a JPEG gave zero frames.
  - Folders left by a killed export (`.making-<pid>-<job>`) are swept on the next start or export, and an ffmpeg still writing into one is ended by its own pid.
- **claude:**
  - A cut with sound going on at both sides is warned about. `t.text`, `t.speed` and sizes refuse absurd values.
  - Covers and labels of 10 s or more stop at the end of the footage.
  - `t.captions({on:false})` works, and so do its look and words.
  - Pieces made by pause shortening get a different framing.
  - There is an hourly cap of 6000 saved changes, counted from the receipts.
  - Missing files are named without folders, and failure messages to Claude are cut to 300 letters.
- **panels (`ui/simple`):**
  - "Exporting" is said once.
  - The undo hints mean something.
  - A grey "Check this" replaces the red mark.
  - Fewer undo buttons: "Undo its work" is gone from the Claude card. "Keep all changes" and "Undo all Claude's changes" remain in "What Claude changed".
  - There is a Copy button beside the address.
  - Thumbnails have placeholders.
  - Notices sit under the top bar.
  - Taking out a file used in clips asks in the middle of the window.
- **desktop:** the note "already in your project" now reaches the window. It used to be added after the change was announced.

**What I changed, for the changes the engineers left to others:**
- **Stop (window):** the panels engineer made Stop send Continue 1.5 s later, because "Stop leaves Claude paused". SPEC 6.6 says Stop and Pause do the same thing, and Claude waits until Resume. So the engine was right, and I **took the workaround out**. The Stop button's hint now says Claude waits until Continue.
- **Huge failure messages (media):** a failed export's message is cut to 300 letters where the job is marked failed (`export.rs` `shorten_failure`). Before, a million-letter caption rode along in the job list to every page. Test: `a_huge_failure_message_is_cut_before_it_reaches_the_pages`.
- **The cap test that failed half the time (core + claude):**
  - Cause: `when()` laid out every label and sound on each call, so 2,000 `t.text` calls took 4.85 s against the 5 s script limit.
  - Fix: new `editor_core::lay_out_main`, the main lane only, used by `when()`. `t.text` also lets go of its copy of the edit before changing it.
  - Result: 4.85 s down to 0.56 s. `one_script_cannot_make_thousands_of_edits_or_changes` now passes in the full run.
- **The new "cut in the middle of sound" warning fired on every cut of the real stream (claude):**
  - On the 2.5 h stream, all 9 clips were flagged, even the joins that pause shortening had put in pauses. The stream has sound under the talk all the time: about 60 of 100 in pauses and 75 in talk.
  - Fix: the edge is now measured from the piece's own floor, its 10th percentile, so a pause over background sound counts as quiet. A piece that is loud all through is still flagged.
  - Result: no more such warnings on the stream. The planted-loudness tests still pass.
  - New test: `a_cut_in_a_pause_over_steady_background_sound_is_not_warned_about`. It fails with the old rule.
  - Not proven: that it still catches every real bad cut on the stream. Nobody has listened.
- **`jobs()` told Claude where videos are kept (claude):**
  - It printed the raw state, `Done { file: Some("C:\\Users\\...\\exports\\Highlights.mp4") ... }`, which broke the rule that Claude gets only the name.
  - It now says `j1 Exporting Highlights done: Highlights.mp4 (162s)`, `waiting`, `paused at N%` or `cancelled`. I checked this live.
  - There is no unit test, because the test lab cannot finish a real export.
- **The browser test (engine/tests):**
  - The window now lists connections only while Claude is connected, so the test's pretend Claude reports Connected after its script, as the real one does.
  - The test clicks "Undo all Claude's changes", the new name.
  - Claude's change in the test is now a new edit, because a rename alone makes no row in "What Claude changed" (see "Still broken").

**The checks, all run and passing after the last change:**
```
cargo fmt --all -- --check                                                   # clean
cargo clippy --workspace --all-targets -- -D warnings                        # clean
cargo clippy --target wasm32-unknown-unknown -p editor-ui -p editor-ui-simple -p editor-ui-state -p editor-ui-kit -- -D warnings   # clean
cargo test --workspace --exclude editor-media --exclude 'editor-ui*'        # 151 passed, 6 ignored (editor-claude 59 of 59)
cargo test --release -p editor-media                                          # 48 passed, 8 ignored (long video / real Whisper)
cargo test -p editor-ui-simple -p editor-ui-state                             # 14 passed
EDITOR_WEB=<release>/web EDITOR_REQUIRE_BROWSER=1 cargo test -p editor-engine --test browser -- --test-threads=1   # 2 passed, real headless Edge
```
The media and page tests ran before my last claude-only changes, and those crates were not touched after that.

**Release programs:** `crates/desktop/release.ps1 -Out <scratch>/rel` built in 3 min 24 s the first time and 97 s after the last change. The folder holds `editor.exe` with Claude, `editor-do.exe`, `WebView2Loader.dll`, `web/`, `sounds/`, `tools/`, `ffmpeg.exe` and `ffprobe.exe`. **I did not start the window.**

## A whole job again, through execute, on the 2 h 31 min stream

I used a release `editor-dev-claude` with a fresh home and project in my scratch folder, on ports 4340 (page and api) and 4341 (Claude). After the import, everything went through `execute` from `editor-do`.

1. **Import:** the stream and a picture went in through `/api`. `project()` showed "window: closed (working from the tray)" and the model message for the stream.
2. **Words:** I copied the seeded words in and restarted. `project()` showed 16,278 words.
3. **Reading:** one script ran `outline` in 20-minute steps, three `find`s and `sounds`.
4. **Building:** one script made five moments from 40:00 to 2:20:00 with gentle pause shortening (4 pauses, 3.2 s out). The result was 2:42 in 9 pieces.
   - The first time, every moment came with "opens/ends where the sound is going on". That led to the fix above. After the fix, `check()` gave only the same-framing warning and "still as loud at the very end".
5. **Effects:** one script added a reframe, three zooms, three labels (pop in, fade out), three library sounds with the talking turned down, a cover over the stream's captions, and our own captions.
   - The cover answered "i29 would have run 0.8s past the end of the video, so it stops with the video" (new this round).
   - The picture's `t.place` failed clearly with `words_found_twice`. A second script placed it with `which:1`.
6. **Check:** `t.reframe(undefined,…)` and `t.fade("c16",{out:0.3})` cleared two warnings. A smaller zoom cleared the "zoomed softer than the footage" one. The end was `warnings: []`.
7. **Undo:**
   - Claude's `undo()` took back its last script.
   - The person's Undo and Redo through `/api` took a whole script back and put it back, as `history()` showed.
8. **Export:** `t.export({name:"Highlights"})` finished inside the same call in about 30 s. It made `exports/Highlights.mp4`:
   - 162.2 s, 640x360, 30 fps, 4,867 frames, h264 and aac;
   - -14.0 LUFS, LRA 3.5 LU.
9. **Stop:**
   - A second export was stopped by `{"Assistant":"Stop"}` 10 s in, and the script answered "j2 was cancelled."
   - While stopped, a changing script was refused with "The person paused Claude".
   - After Continue, it worked again.
   - No partial file or `.making` folder was left in `exports`.
10. **MCP over HTTP:** on `127.0.0.1:4341/mcp`, `initialize` and `tools/list` give exactly `execute` and `search`.
11. I stopped the server by its process id. Its only child, a conhost, went with it.

## Still broken or not built

- **The pass test with a fresh Claude, real Whisper, and the GPU DLL:** see the top.
- **Nobody has listened to an export or looked at its frames this round.** Sound is judged only by loudness numbers. The sound-edge warning is now quieter on the stream, and it may also miss some bad cuts there.
- **Labels and sounds follow the word times.** When Whisper's words are 0.5 to 3 s off the sound, they land early or late. No check catches a label's own timing. A cut that starts in the previous sentence's tail with no pause (the "STALL" case) is not fixed.
- **The stream's own captions can still show above our cover box**, and the media crate's caption finder can miss them. `t.captions({on:true})` now gives the cover advice when nothing covers the bottom. `check()` does not see text over other things in the picture.
- **"What Claude changed" shows only when there are rows.** A Claude change that makes no row, such as only renaming the project, leaves the person with no one-click "Undo all Claude's changes". Plain Undo still works. The old "Undo its work" button in the Claude card covered this case. Core (`review.rs`) or the window should handle it.
- **Connections show only while Claude is connected.** After a restart, an allowed Claude cannot be removed until it has run a script.
- **The first "Added" row is missing from the change list.** It is probably folded into "New edit" (core `review.rs` around line 302). Not fixed.
- **The export's job title is the edit's name, not the file name.** A video saved as "StopMe" shows as "Exporting Highlights". The 98% wait after "finished" seen by the testers is not fixed either.
- **The window cannot say "speech is running on the processor (slow)".** `WordsStatus` has no field for it (messages/core change).
- **There is no cap on the size of a project itself.** The 6 s slowness with 16,000 items is in core and in the state sent to the pages.
- **A file that cannot be read** is still reported only at export or render. There is no check when it is added.
- **Pause shortening** still copies the clip's framing to every piece in core. The claude crate works around it.
- **None of the `ui/simple` changes has been looked at in the Tauri window.** The desktop engineer loaded /simple in a browser. The window, the tray menu, Quit, the questions on close during an export, and a real drag from Explorer were not run this round. The tray has never been clicked in any round.
- **Not built:**
  - wgpu drawing: export draws on the processor.
  - The on-screen player, timeline and full editor page are on hold, by design.
- **Small things:**
  - MCP `serverInfo` still says "rmcp".
  - The bridge has no TLS and was tested only against a pretend bridge.
- **The bridge folder:** `cargo fmt --all` in `company/app` also reformats `../bridge`, because it is a path dependency. I ran it, so 17 files in `bridge/` now differ from git. They were clean before, and I only ran `cargo fmt` on them, so the change should be formatting alone. Putting them back was refused to me, so I left them as they are and **did not commit them.** The bridge owner should commit or revert them.
