# Build report: the MCP step after the bug round (integrator, 17 December)

All numbers were taken on this computer under the 8-thread cap, with others building at the same time. Each was measured once.

## The big gaps first

- **The PASS TEST has still not been run.** It needs a fresh Claude using only search and execute. I could not start one, so I did the whole job again myself through `execute` (below). That shows the commands work. It does not show that a fresh Claude finds its way with them.
- **Real Whisper has never run.** `turbo.bin` is not on this computer and we may not download it. `editor/tools/models` holds only `vad.bin`. The founder must put `turbo.bin` there. Until then:
  - A fresh project has no words, and `t.add` needs words. So **a fresh Claude cannot do the pass test on this computer yet.**
  - The app now says so plainly, once: "The speech model is missing ... Put the Whisper model file turbo.bin in <folder>". Claude sees "(a place on this computer)" instead of the folder, on purpose. The person sees the real folder in the window.
  - Words start by themselves once the file is there. Nothing has to be reset.
  - For my job I copied words that were seeded earlier from the demo (test only). They are not from our Whisper step.

## What changed in this round

The engineers' fixes, as they reported them. I did not re-check each one by hand, but all their tests pass:
- **core:** a drag flag left behind by a closed page now expires after 10 s.
- **media:** the model message is plain and names a real folder, and short sounds never wait for the model. A file changed after import shows as missing, and export refuses it. `CON` and other device names are refused at once. Export names longer than 100 letters are cut.
- **claude:** 14 of 16 bugs are fixed: `undo()` and `restore()`, short `check()`, warnings always a list, and warnings for captions in the picture, zoom times reframe, and an end in the next sentence. Also search for "shorter" and "history", `sounds('')`, refusal of absurd numbers and of thousands of changes, and clearer errors.
- **panels (`ui/simple`):** rows show a picture, the name, then the status. Problems are said once. There are Play and Take out buttons, plain-word buttons, undo and redo hints, two columns at 1000 px or wider, and Stop also cancels an export from the page.
- **desktop:** refusals name every file, messages stay until closed, a dropped file keeps its name, and a second copy of a file is noted.

**What I changed, for the changes the engineers left to others:**
- `engine/server.rs`: when a page's event connection closes, its drag is let go at once.
- `claude/door.rs`: a script waits 11 s for the person's hand, longer than a drag can last (`DRAG_EXPIRES` is now public), so a forgotten drag no longer refuses Claude's first edit.
- `claude/host.rs`: `project()` now marks a file that is gone or changed as "MISSING or changed since it was added".
- `engine/keep.rs`: answering "Finished" first writes down exports that are done, so the window's list no longer lags behind a finished export.
- `claude/door.rs`: the window's last-job line now says "Started 1 video(s)", "Changed 85 s of the edit" or "Changed the edit", not "0 s changed".
- `claude/lib.rs`: **Stop now cancels the exports Claude started.** Tested: an export was cancelled at 25 % and its script answered "j2 was cancelled".
- `messages` + `media/work.rs` + `ui/simple`: `MediaStatus.app_sound` is new. The window's media list hides the app's library sounds, as `project()` already did.
- `ui/simple/main.rs`: **the desktop engineer's lasting problem messages were collected but never shown** (the `Problems` view was missing). They now show above the bottom of the window, each with Close.
- `desk/files.rs`: a brand-new project with no steps no longer says "did not close properly".
- `engine/server.rs`: a page that is not built now answers "Not found ... build it with ./build-page.sh --dist ..." instead of "os error 3".
- Tests: `words_that_are_not_written_down_yet_are_a_plain_wait` used to fail because this computer has no model. It now uses a stand-in Whisper folder, so it tests the wait and not the computer. The browser test now uses the new button names ("Disconnect", "Undo its work").
- One clippy fix in `ui/simple/src/say.rs`.

**The checks, all run and passing:**
```
cargo fmt --all -- --check          # clean for the app; files in ../bridge still differ (not ours, untouched)
cargo clippy --workspace --all-targets -- -D warnings                      # clean
cargo clippy --target wasm32-unknown-unknown -p editor-ui -p editor-ui-simple -p editor-ui-state -p editor-ui-kit -- -D warnings   # clean
cargo test --workspace --exclude editor-media --exclude 'editor-ui*'      # 138 passed, 6 ignored
cargo test --release -p editor-media                                        # 41 passed, 8 ignored (long-stream tests)
cargo test -p editor-ui-simple -p editor-ui-state                           # 10 passed
EDITOR_WEB=<release>/web EDITOR_REQUIRE_BROWSER=1 cargo test -p editor-engine --test browser -- --test-threads=1   # 2 passed, real headless Edge
```

**The release programs:** `crates/desktop/release.ps1 -Out <folder>` built in 3 min 23 s (both pages, `editor.exe` with Claude, `editor-do.exe`, `WebView2Loader.dll`, `web/`, `sounds/`, `tools/`, `ffmpeg.exe`, `ffprobe.exe`). I did **not** start the window this round. The window, tray, Quit and reopening were not run again.

## A whole job again, through execute, on the 2 h 31 min stream

I used the release dev server, a fresh home and project in my scratch folder, and ports 4336 and 4337. After the import, everything went through `execute` from `editor-do`.

1. **Import:** the stream and a picture went in through `/api`. `project()` then showed the model message, as it should.
2. **Words:** I copied the seeded words into the project and restarted. `project()` showed 16,278 words.
3. **Reading:** one script with `outline` (20-minute steps), three `find`s and `sounds`.
4. **Building:** one script made five moments from 40:00 to 2:20:00, with gentle pause shortening (4 pauses, 3.2 s out). The result was 2:43 in 9 pieces.
5. **Effects:** one script added:
   - a reframe and three zooms;
   - three labels with pop in and fade out;
   - three library sounds with the talking turned down;
   - a blurred cover over the stream's own captions, and our own captions.

   The picture's `t.place` failed with a clear `words_found_twice`. A second script placed it with `which:1`.
6. **Check:** `t.check()` found three problems in turn, and its own fixes cleared each one:
   - Same-framing joins. `t.reframe(undefined, {...})` cleared them.
   - "Still as loud at the very end: someone is still talking" (new). `t.fade("c16",{out:0.3})` cleared it.
   - A zoom softer than the footage allows, 1.8x combined (new). A smaller zoom cleared it.

   At the end it said `warnings: []`.
7. **Undo:**
   - Claude's own `undo()` took back its last script. `history()` showed it as "(undone)".
   - The person's Undo and Redo through `/api` took a whole script back and put it back.
8. **Export:** `t.export({name:"Highlights"})` made `exports/Highlights.mp4`:
   - 163.0 s, 640x360, 30 fps, 4,890 frames, h264 and aac;
   - -14.0 LUFS, LRA 3.5 LU;
   - it appears at once in the "Finished" answer, and the receipt records 163.0 s exported.
9. **Stop:** a second export was cancelled by Stop, and Continue worked afterwards.
10. **MCP over HTTP:** on `127.0.0.1:4337/mcp`, `initialize` and `tools/list` give exactly `execute` and `search`.
11. **Frames:** I looked at one sheet of 4 frames. The label, the zoom, our captions and the "Final approach" label show.
12. I stopped the server by its process id. It left no child processes.

## Still broken or not built

- **The pass test with a fresh Claude** and **real Whisper**: see the top.
- **The stream's own captions still show above the cover box** at about 2:06. They sit higher than the box. `check()` warns only when a clip has no cover or is zoomed, not when the cover is in the wrong place.
- **The first label sits over the stream's donation pop-up.** `check()` does not see text over other things in the picture.
- **Nobody has listened to an export.** Sound is checked only by loudness numbers.
- **None of the `ui/simple` changes has been looked at on screen.** That covers the panels work, the problems list and the hidden library sounds. They compile and the browser test passes, but I took no screenshot of the window. The look at 716x1249 and 1100x760 is unchecked.
- **The window, the tray menu, Quit, the questions on close during an export, and a real drag from Explorer** were not run this round, and the tray was never clicked in any round.
- **Partly fixed:**
  - "The last moment ends in the next sentence" was fixed only on a made-up case. The cleaner fix in core (`pause_before` in `crates/core/src/words.rs` looking for silence from the word's start) is not done. I left it, because I could not reproduce the bug on real data.
  - There is no per-hour cap on edits.
  - Speed 0 and tiny speeds are not refused.
  - A long folder path can still make an export fail with the system's own error.
  - A file overwritten with one of the same size is caught only at export.
  - A video with only a tone, or a long sound file, still shows the model message while the model is missing.
  - Dropping the same file twice adds it twice, with a note.
- **Not built:**
  - wgpu drawing: export draws on the processor.
  - The on-screen player, the timeline and the full editor page are on hold, by design.
  - Claude cannot find a face or burnt-in captions by itself. It must look at a still.
- **Small things:**
  - MCP `serverInfo` still names itself "rmcp".
  - Finished-video paths mix `/` and `\`.
  - A drag from one page is let go when any page's connection closes. With two windows open, one closing ends the other's drag early. That is harmless, because Claude only waits for it.
- **The bridge connection** has no TLS and was tested only against a pretend bridge.
- An older `editor.exe` "Entry Point Not Found" dialog from another agent may still be on the desktop. It is not mine, and I left it alone.
