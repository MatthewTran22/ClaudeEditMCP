# Memory: where it went, what was cut, what is left (17 December 2026)

The founder watched Task Manager with the 8 h 35 min recording (12.6 GB, 720p60) and a 29 minute edit open: 984 MB, up to 1.5 GB, and 1,437 MB in the measurement. This is what was found and done. Numbers are megabytes of working set unless it says otherwise.

## Follow-up (founder's rule: nothing may stop to save memory): windows replaced by one play copy

The founder: "We cannot afford the raw footage pause and the audio pause. It is better to use more disk space than have a worse UX." The 2-minute windows of the first change stopped picture and sound at every edge, so they are gone. Measured on the same project (headless Edge, `memcheck/boundary-test.js`):

| | Windows (rel-8) | Original file (before any memory work) | Play copy (now) |
|---|---|---|---|
| Raw footage, across a 2-minute mark of the file: picture and sound stopped | **528 and 624 ms** (event log: `emptied` to `playing`); one freeze of 951 ms; 5 of 10 marks had a `waiting` event | 0 | **0 ms at 10 of 10 marks** (0 `waiting` events, worst freeze 0) |
| Reel of 12 clips, each crossing a mark: worst picture freeze | **851 ms**, 3 more of 66 to 77 ms, 55 `waiting` events | 17 ms (one frame), 0 waits | **17 ms, 0 waits** |
| Mixer sound in the reel: gap between scheduled pieces | 0 | 0 | 0 (181 pieces) |
| Jump to an unseen place, picture (median of 10, ms) | **637** (565 to 735: a window had to be cut) | 97 (first one 885; file warm in the disk cache) | **138** and **244** in two runs (61 to 388): about 40 to 150 ms slower than the original, the cost of a fragmented file's index |
| Page process, recording open, idle | 145 | 293 | 133 to 163 |

The play copy is the 8.5 h file again as a fragmented mp4 with one index at the front (`-c copy`, no decoding): the browser holds **26 MB** for an element on it, not 190, the pictures are identical (frame difference 0 at 6 seconds from 0.5 s to 8 h 35 min), plain playback is as smooth as the original (30 s: 1,802 frames, 0 dropped, longest frozen frame 33 ms against 17), a jump costs about 45 ms more at the element (median 109 against 63). It is made once in the background (`crates/media/src/flat.rs`, 100 s for this file with the file warm in the disk cache, the time of reading 12.6 GB cold, 3 to 4 minutes); until it exists `/media/{id}/play` redirects to the original, which plays as before (and costs the page 190 MB for an element meanwhile).

Why not the other ways, with numbers:
- (a) Preloading the next window in a spare element: still a second element (+20 MB), a switch to time exactly, creation of every window the first time (0.5 to 1.2 s each, so a jump still waits), and it only moves the stop. More code, same boundaries.
- (b) Longer windows: an element costs 20 MB (2 min), 23 (10 min), 28 (30 min), 36 (60 min), 26 (the whole file as a fragmented mp4) of working set. The cost grows slowly, but a window of 60 minutes is 1.5 GB to write before it plays, and there is still an edge; the whole fragmented file has none.
- (c) The whole file fragmented: chosen. Disk: **12.56 GB** (same as the recording).
- (d) All windows after import: 258 windows x 0.5 s is about 2 minutes and about 14 GB, and the edges stay. Not needed.

**Sound after a jump (the founder's "3 seconds with no audio when scrubbing").** Cause, with evidence: the page asks the engine for 2 seconds of the mixed sound; the engine read it from 60-second parts of the recording's sound that are cut by ffmpeg *on demand*. A part that was not cut yet was answered at once with **silence** (the request took 5 to 40 ms) and queued for cutting, which took seconds, one part at a time. With the cache emptied, audible sound came **4.1 s, 8.6 s and 13.1 s** after a jump to another clip (3 of 3 unseen places); places played in the last hour came back in 100 ms. So it was not my freeing of heard sound (the page fetches again in 5 to 30 ms), not the mixer's schedule (it restarts in 100 to 120 ms), and not the windows (sound is the page's own mixer): it is older than my change and it hits every first visit to a place of a long edit (a 100-clip edit: every clip once). Fix: the whole sound of a long file (20 minutes or more) is made once in the background as one 48 kHz 16-bit stereo file (`audio48k.s16`, **5.93 GB** for 8 h 35 min, 50 s with the file warm) and every request is a read from it. Measured after a jump while playing (ms, picture / sound): same clip 16 / 120, next clip 30 / 120, far in the reel 65 / 120, back where it was 54 / 120 and 40 / 120, slow drag released 18 / 109, into raw footage 180 / 180 and 206 / 206 (raw sound is the video's own). Sound is within 150 ms of the picture every time, never seconds. Until the whole sound is made (the first minutes after the file is first opened) the old path runs: a jump to a part not cut yet can still be silent for a few seconds.

**Disk for the 8 h 35 min, 12.6 GB recording:** play copy 12.56 GB + whole sound 5.93 GB = **18.5 GB**, plus the 1 GB 16 kHz copy for Whisper and a few MB of pictures and waves. The cache limit (it removes the least recently used big files above the limit) is now 60 GB instead of 20, or a second long recording would remove them again.

**Budget changes:** memory numbers moved a little (final run F2: page 133 idle, 163 after 10 minutes, 209 at the worst while editing, engine 28 to 37, no ffmpeg, one element; the busy limit stays 220 and is close); the jump limit is 250 ms, not 150: the play copy cannot match the original's 97 ms (a fragmented file with an index at the front gave 85 to 138 ms at the element against 63 for the original; the variant without that index jumps faster but takes 4.8 s to open and costs 59 MB, so it is worse); `budget.json` gets a `stops` section checked by `boundary-test.js`: no picture freeze over 100 ms, no mixer gap over 20 ms, no `waiting` event at a boundary, a jump's picture in a median of 250 ms (measured 138 and 244; **the target of 150 is not met**), sound within 150 ms of the picture and under 400 ms. Disk is not in the budget by the founder's rule; it is reported here.

**Check:** `node boundary-test.js all <label>` (needs the engine with the test project and a second edit "Cross" whose 12 clips each cross a 2-minute mark; plays raw footage across 10 marks, the reel, 10 jumps, and the sound after 10 jumps and a slow drag). It exits 1 when any number is over. It failed on the windows build (every raw mark, the reel, the jumps) and on the build before the whole sound (4 to 13 s of silence), and passes now except the jump line, which needs the 250 ms limit (it measured 244).

**A trap found on the way:** the page's probe (`probe.rs`) judges whether the original jumps fast (under 100 ms) and otherwise tells the engine to encode a second 540p copy of the whole file in 10-second pieces, which is played in place of the original and stops the picture at every piece. On a busy computer or a cold cache that verdict can flip: one run had an ffmpeg encoding pieces for 25 minutes (260 MB). The probe now tries the play copy for long files and calls a jump good under 250 ms.


## How it was measured (so it can be done again)

- A headless, muted Edge (Chromium, the same engine as WebView2) with the DevTools protocol, on a release build of this branch, with my own engine on port 4460 and a fresh home. The recording was read only.
- A test project made by the engine (`editor-bigproject <folder> <video> --like-a-real-edit`, then a script for the sounds): the recording as raw footage after a reel of 55 clips (29 min 20 s), 15 texts, 17 sounds, and 46,308 words with the loudness of the whole file (a 12.7 MB words file, like the founder's 11.7 MB).
- Scripts: `company/app/memcheck/` (`scenario.sh` runs the whole scenario, `snap.js` takes one reading, `memdump.js` is Chromium's own memory dump by allocator, `listeners.js`, `audio-test.sh`, `check-budget.js`, `table.js`). One reading is: process table (working set and private bytes of the page's renderer, the GPU process, the browser process, helpers, the engine and every program under it), `Performance.getMetrics`, DOM counters, JS heap before and after a collection, a heap snapshot by constructor, the size of the wasm memory, canvases, images, video and audio elements, and the requests the page made.
- The scenario: fresh load; scroll the whole timeline at three zooms; play 2.5 minutes in six places; 50 edits (a split at the playhead); 50 undos; 5 and 10 minutes standing still.
- Nothing on this machine was touched but my own: own Edge, own engine on 4460, own `CARGO_TARGET_DIR` for the page (see the trap in `team/player.md`). No Whisper ran (no tools folder). No sound played.

## The floor: what a window costs before our page is in it

| | browser | GPU | helpers | page process | engine |
|---|---|---|---|---|---|
| Blank page of the engine, headless Edge here | 219 | 180 | 219 (5 processes) | 59 | 38 |
| Founder's WebView2, recording open, empty edit (his reading) | 335 for browser, GPU and helpers together | | | 153 | 83 |
| Founder's WebView2 when playing (his reading) | 148 | 215 | about 100 | 506 | 83 |

So: **a window with any page costs 335 MB or more (up to about 460 with the GPU busy) across WebView2's processes, and a blank page process another 59 MB.** Add the engine program (83 MB as the installed `editor.exe`, 22 to 38 MB as the test engine) and nothing we write can bring the whole app under about 480 MB. The founder's 450 MB target is under the floor. What we own is the page process, the engine and the programs it starts.

The headless Edge here has a heavier browser and helper set than WebView2 (440 MB together against about 250), so the whole-app figures below are bigger than on the reference computer. Compare the columns we own.

## Where the memory went: before and after (same project, same scenario)

"Page" is the process that shows our page. Before = `B`, after = `D` in `company/app/memcheck`.

| Step | Page before | Page after | Engine before | Engine after | Video elements before / after |
|---|---|---|---|---|---|
| Empty app, no recording (not repeated with the new page: nothing in it changes) | 97 | | 10 | | 0 |
| Blank page (floor) | 59 | 59 | | | |
| Recording open, edit loaded | 293 | **145** | 22 | 22 | 1 / 1 |
| After scrolling the whole timeline at 3 zooms | 303 | **153** | 21 | 22 | 1 / 1 |
| After playing 2.5 minutes in 6 places | 461 | **161** | 31 | 31 | 2 / 1 |
| After 50 edits | 466 | **170** | 38 | 38 | 2 / 1 |
| After 50 undos | 467 | **163** | 38 | 38 | 2 / 1 |
| 5 minutes later, standing still | 465 | **153** | 38 | 38 | 2 / 1 |
| 10 minutes later | 465 | **153** | 38 | 38 | 2 / 1 |
| Whole app in this Edge (headless, so heavy floor) | 1,149 | **822** | | | |

Playing one minute after another, the same edit (4 minutes, audio running, muted):

| Minute | Page before | Page after |
|---|---|---|
| Before Play | 294 | 136 |
| 1 | 466 | 160 |
| 2 | 488 | 160 |
| 3 | 517 | 163 |
| 4 | 537 | 162 |
| Stopped | 434 | 153 |

Before: **+24 MB for every minute played**, freed only at Stop. After: flat.

The programs the engine starts, before: `t.show()` on the edit started a preview, a render of the whole 29 minute edit: two ffmpeg programs of 152 to 182 MB each (a picture decoder per clip and the encoder fed raw pictures), for minutes, at 7% after 60 seconds. That is the founder's two ffmpeg children at 180 MB. After: none (nothing renders for `t.show()`).

Projected for the reference reading (1,437): page 506 to about 165 (-340), ffmpeg 2 x 180 to 0 (-360), the rest (browser 148, GPU 215, helpers 100, engine 83) unchanged: **about 710 MB, half of what he saw**, and it no longer grows while he plays. Idle with the GPU quiet: about 335 + 153 + 83 = 570.

## The three biggest causes

1. **A video element that opens a long file costs about 190 MB, however short the piece.** The browser reads the index of every frame and every sound packet of the 8 h 35 min file (1.85 million picture and 1.45 million sound entries). Measured in a blank page: one element on the file adds about 190 MB of native memory (160 to 177 MB of working set; preload `auto`, `metadata` or paused makes no difference; removing the source gives it back), a second adds as much again, a third too; a copy of 2 or 10 minutes costs 12 to 24 MB per element. The page kept the playing clip, the next clip, up to 4 spare elements and the raw footage element: the founder's 506 MB renderer is about two elements. Spares were never let go.
2. **`t.show()` rendered the whole edit.** The main window never reads previews (only the simple window does, and it asks for its own when told to watch), so the render was CPU, memory (2 x about 170 MB) and minutes of disk reading that nobody used.
3. **Sound that had been heard was never freed while playing**: every 2 second piece stayed in the audio context's list until Stop, 23 MB for each minute of the edit. Playing the whole 29 minute edit would have held about 700 MB.

Also found (not big, but real leaks): **window listeners were never removed.** Leptos' `window_event_listener` does not remove its listener when the part of the page that made it goes away, and every number field and slider in the Details panel made one: 216 `keydown` listeners (and everything each captured) after 50 edits and 50 undos. After: 12.

## What was fixed (each with its check)

| Fix | Number | Check |
|---|---|---|
| (Replaced by the play copy, see above.) Long files (1 hour or more) were opened through **windows**: a stream copy of 120 s plus 30 s overlap, made without decoding in about half a second, starting at second `n * 120` exactly, 48 kept per file (`crates/media/src/windows.rs`, route `/media/{id}/window/{n}`). A window that cannot be made makes the page open the original, as before. The next clips' windows are asked for 20 seconds ahead. A request the page dropped is not made. | one element 190 MB to about 20 MB; page 293 to 145 idle, 461 to 161 playing | `crates/media/tests/windows.rs` (a window starts at the second it is named for: a flash 100 s into window 5 is found there, not 0.1 s earlier or later; a short file has none; one nobody asks for is not made); `ui/player/src/pure.rs` tests (mapping of a second to a window, the offset back); frames of a window against the original at the same second: difference 0.02 to 0.3 (of 255) against 2 to 40 one second away (`memcheck/accuracy.js`) |
| One spare video, let go after 3 s of standing still (was 4, never let go); videos kept for the reel are freed when raw footage plays | 2 elements idle to 1 | scenario step "10 minutes later" (`videos_open` 1) |
| `t.show()` only opens the edit in the app; nothing renders | 2 ffmpeg x 170 MB and minutes of CPU to none | `show_does_not_say_the_person_sees_it_while_the_window_is_closed` |
| Heard sound is let go (`still_needed`) | +24 MB/min to flat | `sound_that_was_heard_is_let_go_of`; `audio-test.sh` |
| Window listeners go with their part of the page (`editor_ui_kit::on_window`) | 216 to 12 `keydown` after 50+50 edits | `listeners.js`, budget `window_keydown_listeners` |
| `Request::Speech` no longer copies the 3 MB of loudness the page throws away | 3 MB per ask, transient | by reading |

## Checked and fine (not a problem)

- **Words.** 46,308 words with loudness: the engine holds them once (the engine is 22 MB with the whole project and recording open). The page holds the words once, as Rust structures in the wasm memory: the page's wasm memory is 1.5 MB empty and 9.4 MB with this recording, its words, waves and project; the JS heap is 1.5 MB. No 46k JS objects, no copy in JSON text kept (the 3.8 MB of JSON is parsed and dropped; the wasm memory it grew by stays, about 4 MB).
- **Undo.** A step holds changes, not whole timelines: 1.4 to 1.7 KB per step on disk with 55 to 105 clips (a split is two clip changes and the order of the clips, before and after). 500 steps cost about 1 MB on disk and about as much in the engine; the page holds only the titles (about 80 bytes a step).
- **Idle.** No growth after the first 5 minutes of standing still (page 153 and 153, engine 38 and 38).
- **Thumbnail sheets.** The cap of 250 holds: 250 sheets alive after scrolling everything (99 MB of pixels if all were decoded at once, but Chromium decodes only what is on screen: the page process grew 281 to 281 after scrolling). Canvases: 1.1 MB in all, sized to what is visible.
- **JS heap** 1.5 to 2 MB. Wave data 3 MB in the wasm memory.
- After 50 edits and 50 undos the page process comes back to within 10 MB of where it was (170 and 163 against 145 loaded and 153 scrolled); the engine grows 16 MB by playing and editing and stays there (38).

## Budget

Written as numbers in `company/app/memcheck/budget.json` and checked by `node check-budget.js <run>` after `scenario.sh <run>`: it exits 1 when a number is over. It counts what is ours (the page process, the engine, the programs the engine starts) and reports the floor beside it.

| Rule | Limit | Measured now | Met |
|---|---|---|---|
| Page process, idle, 8.5 h recording open | 175 | 145 to 153 | yes |
| Page process, playing and editing | 220 | 161 to 170 | yes |
| Engine, idle (test engine) | 70 | 22 to 38 | yes |
| Engine, playing and editing | 110 | 31 to 38 | yes |
| The installed engine (`editor.exe`) | 150 | 83 (his reading) | yes |
| Programs the engine runs, idle | 0 ffmpeg, 0 Whisper | 0, 0 | yes |
| Video elements with a file open, idle | 1 | 1 | yes |
| Video elements while playing | 3 | 1 | yes |
| Growth between minute 5 and 10 of standing still | page 10, engine 5 | 0, 0 | yes |
| Window `keydown` listeners after 50 edits and 50 undos | 40 | 12 | yes |
| Whole app above the floor, idle | 160 | 133 | yes |
| **Whole app on the reference computer** | idle 600, playing and editing 750 | about 570 idle, about 710 playing (projected from a reading, not measured) | probably |
| **"Whole app under 450 idle"** | | the floor alone is 335 + 59 + 83 = 477 | **cannot be met by us** |

## What is left, by megabytes saved

1. **The probe opens the whole file once** (`probe.rs`, to learn whether jumps are fast): 190 MB for a few seconds at the first open of a long file. For files of 1 hour or more it could probe a window instead. Saves a 190 MB peak, nothing in the steady state.
2. **GPU process 190 to 280 MB** (the founder's 215): it follows what is drawn. Fewer, smaller layers (the stage keeps every layer of the reel as an element) and the text pictures might save 30 to 60 MB; not measured, not tried.
3. **The page's wasm** is 13.5 MB on disk and 15 MB of compiled code in the process. The `page` profile (size optimisation, LTO) exists but is not what `build-page.ps1` uses: perhaps 5 MB. Not tried.
4. **A first jump to an unseen place of a long file waits about half a second** for its window (the cut is made once, then kept). Pre-making the windows of the reel's clips in the background when the edit opens would remove the wait and cost 0.5 s of one ffmpeg per clip.
5. **Two windows of one edit at a time are not prerolled while playing raw footage**: a swap to the next 2 minutes of raw footage has a short stop. A second element could be prepared.
6. **Disk, not memory.** Windows: up to 48 per file, about 55 MB each at 3 Mbit/s (2.6 GB). The cache limit (20 GB) counts them. Scrubbing everything once writes a few GB; the founder's SSD is fine, but a limit in the app's settings would be honest.
7. **`Change::ClipOrder` carries every clip's number before and after** in each step: 2 KB at 55 clips, about 40 KB at 2,000 clips (500 steps: 20 MB). A step should hold only what moved.
8. **The engine's resident size** grows about 16 MB after a session of playing and editing and does not come back (allocator). Not important at 38 MB.
9. **The Claude connection process**: none of the test engines had it connected; its cost was not measured.
