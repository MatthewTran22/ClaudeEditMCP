# Import speed: the 8 h 35 min VOD (investigation, 17 December 2026)

Measured on the running app (editor.exe 28480, release folder rel-next) on the founder's PC (i5-13600K, 20 threads, RTX 3060), and read from the code. Nothing was built or changed. The file in the project is `xqcTest.mp4` (12 595 551 484 bytes, 1280x720, 60 fps, H.264 Main, AAC, 3.26 Mbit/s, 30 899 s = 8 h 34 min 59 s). ffprobe on the header takes 0.56 s.

Numbers marked (m) were measured, (e) are my estimates, (c) come from reading the code.

## 1. What the 50% is

The "Getting xqcTest.mp4 ready" bar is `work.rs status()`: the plain average of a few yes/no and fraction parts. For this file the parts are:

| Part | Counts when | Here |
|---|---|---|
| Sound pass (wave, loudness, 16 kHz copy) | `wave.bin` and `loud.bin` exist: 0 or 1 | done at 15:20:51 |
| Picture sheets | the file `thumbs/done` exists: 0 or 1, nothing in between | done at about 15:23:32 |
| Preview copy | only if the page said the original plays "slowly" or "not" | not part of it: no `pieces` folder, the original plays |

So 50% = (1 + 0) / 2. The bar sat at exactly 50% from the end of the sound pass until the sheet pass ended: **about 2 min 40 s** (m). The founder's "3 to 5 minutes" fits: the sheet pass ran 15:20:07 to about 15:23:32 = **3 min 25 s** (m), and the page may be a little behind.

It was not stuck and it is not the bug fixed in a4c26c5. That bug rebuilt everything for sheets asked past the end. Here one ffmpeg ran normally the whole time, CPU time 208 s after 195 s of wall time (about one core, m), and wrote one sheet file every 0.65 s on average, 309 in all (m). It is a slow step shown by a bar with no steps inside it. It is done now: `thumbs/done` exists, 309 sheets, 6.8 MB.

What would never sit still: the sheet pass can report real progress for free. Sheets are written in order into `thumbs/`, and the total is known before it starts (30 899 s / 5 s / 20 per sheet = 309). Counting files gives "sheets 140 of 309". Nothing in the code does this today. `Job.seconds_left` is also always `None` for media work (work.rs lines 983 and 998; only export fills it), so no "time left" is ever shown for getting a file ready or for words.

## 2. Every step of an import, in order (c, with times m)

All times are for this file, import started 15:20:04 (the file dialog took 7.9 s of that: "PickFiles took 7888 ms" in editor.log; ffprobe itself is 0.56 s).

| # | Step | Produces | Needed before the person sees and plays the video? | Runs | Uses the graphics card? | Passes over the 12.6 GB file | Time here |
|---|---|---|---|---|---|---|---|
| 1 | `probe`: ffprobe header + fingerprint (first and last 1 MB) | name, length, size, rate; the item on the timeline (raw footage) | yes, nothing shows before it | first, alone | no | none (2 MB) | under 1 s (m) |
| 2 | The page tries to play the original (`OriginalPlays`) | says "Original" or "Slowly" or "Not" | yes for playing; if "Original", no preview copy is ever made | in the page | the browser's own decoder (unknown from outside, not observed) | reads from the playhead | not observed |
| 3 | Sound pass `audio_pass`: 3 ffmpegs at once, each decodes a third of the audio to 16 kHz mono, plus wave and loudness every 10 ms | `audio16k.s16` (989 MB), `wave.bin`, `loud.bin` (3.1 MB each) | no, but the wave grows on screen while it runs, and Whisper and Claude's `outline` need it | ffmpeg thread 1, alongside step 4 | no (audio decode is CPU) | 1 (all three share one read: AAC is interleaved with the video, so the demuxer reads it all) | 15:20:07 to 15:20:51 = **44 s** (m) |
| 4 | Sheet pass `thumbs_pass`: ONE ffmpeg, `-skip_frame nokey`, `fps=1/5`, scale 96x54, `tile=20x1`, JPEG | 309 sheets of 20 pictures, 6.8 MB | no, but until it ends there are no pictures on the timeline strip | ffmpeg thread 2, alongside step 3 and step 5 | **no**: no `-hwaccel`, software H.264 decode of about 15 400 key frames (a key frame every 2 s), 1 core | 1 (reads everything: 61 MB/s) | 15:20:07 to about 15:23:32 = **3 min 25 s** (m) |
| 5 | Facts: 12 single-frame ffmpeg seeks to look for burnt-in captions | `facts.json` | no | ffmpeg thread 3 | no | 12 small seeks | about 13 s (m: file written 15:20:20) |
| 6 | Words, Whisper (`hear.rs`): first 60 s, then 10 minute parts, always from minute 0 on, one `whisper-cli` process per part | `words/m2.json`, grows every part | no; Claude's words and captions need them | its own thread, starts when step 3 has finished, **by itself, no one asked** | **yes**: ggml-cuda, GPU 86 to 100% busy, decoder 0%, encoder 0%, about 4.8 GB video memory (m) | none on the video: it reads the 989 MB 16 kHz copy, and re-reads all of it into memory for every part (about 50 times) | see section 3 |
| 7 | Sound for playing: 60 s of 48 kHz stereo, one ffmpeg `-ss` per part, as the playhead moves | `sound/N.s16`, up to 60 parts kept | yes for hearing it, made on demand ahead of the playhead | on demand | no | small seeks | not observed |
| 8 | Preview copy (10 s pieces, 540p30, h264_nvenc p1) | `pieces/N.mp4` | only if the original does not play | on demand, playhead first | **encode yes** (NVENC), decode no | one seek per piece | not made for this file |

Passes over the whole 12.6 GB: **two** (steps 3 and 4), running at the same time, so the disk is read about twice (the page cache cannot hold 12.6 GB). Everything else reads small parts or the 989 MB audio copy. Hardware decode is used nowhere (`grep hwaccel/cuda/nvdec` finds nothing in crates/media); the only graphics-card uses are NVENC for preview pieces and export, and CUDA in Whisper. The ffmpeg build lists `cuda`, `d3d11va`, `h264_cuvid` as available.

## 3. Whisper on this file (m)

- Parts: 60 s, then 600 s each, each a new `whisper-cli` process (model `turbo.bin`, `-dtw`, auto language, default beam settings: the faster `-bs 1 -bo 1` is only used on a CPU-only machine).
- Heard at 15:22:55: 51 min (2 min 4 s after the sound pass ended, about 25x real time, but the first parts include a lot of silence).
- Since 15:24:17 the steady rate is **32 s per 10 min of video, about 19x real time** (checked at 61, 71, 81, 91 min).
- At 15:26:07 it had heard 91 min and 13 495 words; the GPU was at 100% (m).
- Estimate for the rest: 424 min to go, about 42 parts at 32 s = about 23 min. **Whisper ends around 15:49 (range 15:45 to 15:55)**, so the whole import is **about 29 min** (e), almost all of it Whisper. Speech-dense parts take longer.
- Not measured, estimated: each part starts a new process that loads the 1.6 GB model again, probably 3 to 6 s of the 32 s.
- Useful already: words of minute 0 to 1 were there about 15 s after the sound pass; minute 0 to 30 about 2 min after it. The design (first part short, playhead first, `wanted_words`) is right for "Claude starts on the first stretch". It is just not asked for: it runs the whole file from minute 0 with no one asking, which is what the founder saw on the GPU.

### Time table for this file

| Step | Minutes now | What the person can do meanwhile |
|---|---|---|
| Choose file, probe | 0.1 | video appears on the timeline as raw footage |
| Sound pass | 0.7 | wave fills in while it runs |
| Sheet pass (50% bar sits here) | 3.4 | scrub and play the original (if the page decided "Original"; I could not look at the window); no pictures on the strip |
| Facts | 0.2 | nothing |
| Words, first 60 s / first 30 min / everything | 0.25 / 2.5 / about 28.5 (e) | Claude can read words of what is heard; "words: N% heard" |
| **Everything done** | **about 29** | |

## 4. What the cache scales to

Earlier 2 h 31 min stream, 360p, measured in `edtest/show`: 277 MB 16 kHz audio + 198 MB playing sound + 2.5 MB sheets + 1.8 MB wave/loud = about 480 MB (the founder's 450 MB).

For 8 h 35 min at 720p60:

| What | Size | How |
|---|---|---|
| 16 kHz audio | 989 MB (m, exact: 32 kB per second) | grows with length only |
| wave + loudness | 6.2 MB (m) | |
| picture sheets | 6.8 MB (m) | sheets are 96 px wide, resolution does not matter |
| words json | about 30 to 40 MB when done (e; 9.4 MB at 91 min, and the whole file is rewritten after every part) | |
| playing sound | at most 691 MB (60 parts of 11.5 MB kept, c) | only what was played |
| preview copy | none for this file; if the original did not play, 540p30 NVENC pieces, about 9 to 11 GB (e, a guess from 2.5 Mbit/s) | the default cache limit is 20 GB |

So about **1.1 GB right after import, up to about 1.8 GB after playing**. Resolution and frame rate do not change it; only a preview copy would. The project folder is 984 MB right now (m).

## 5. What the person sees and can do while this runs (c, plus the log; I did not look at the window)

- Play and scrub: yes as soon as the page says the original plays (step 2). The sound for playing is cut on demand, a minute ahead.
- Progress: "Getting xqcTest.mp4 ready, 50%" for 3.4 minutes, then 100%. After that a second line "Writing down words N%" (percent of the whole file heard) for about 28 minutes. **No time left is ever shown** for either.
- The Words tab says "No words" when words are not started (say.rs line 95), which reads as "this video has no speech", not as "not made yet".
- Claude: `project()` says "words: N% heard"; a words, find, or add-by-words script on an unheard stretch returns `words_not_ready` ("still being written down (N% so far)": N is the whole file, not the stretch). The door waits for the stretch up to 150 s and runs the script again (door.rs), so it works, and a 40 minute read takes about 2 min.

## 6. The founder's change: words only on request

### Where words start today
`hear.rs pick_words()` is called in a loop by `whisper_thread`. It takes every file with sound that is not `finished`, whose `audio16k.s16` and `loud.bin` exist, and returns the next gap from `target`, which is 0 when nothing is asked. That default is the whole "start by itself" behaviour. `wanted_words` (one slot) only moves the target. Nothing in import calls it; it simply wakes up.

### What already exists and does not change
- Range storage: `Speech { words, heard: Vec<Span>, quiet, finished }`; `Speech::put` replaces the words inside a part and merges spans; `finished` becomes true only when `next_part` finds no gap in the whole file. `hear_part` already listens from `from - 2 s` to `to + 2 s` (PAD) and keeps the words that start inside `[from, to)`, so no word is cut at an edge, and the `words/m2.json` file already holds partial results across a restart (`heard` list). `words::correct` uses `delay.txt`, measured on whichever part is first.
- A way to ask for a range: `Media::wait_for_words(media, from, to, longest)` (media/lib.rs line 289) sets `wanted_words` and waits; `claude/host.rs need_words` and the door loop use it.
- A person's button: the media right-click "Write down the words" sends `Request::WriteDownWords { media }`.

### Changes, part by part

1. **Stop the automatic start** (hear.rs `pick_words`). Keep a list of asks: `words_asked: Vec<(MediaId, from, to)>` in `Shared`, replacing the single `wanted_words` slot (two asks, say Claude's and the person's, would overwrite each other today). `pick_words` returns only a gap inside an ask, nearest the playhead if the ask is large, using `next_part` clipped to the ask. No ask: the thread sleeps. Small to medium. Asks are written to the project folder so a restart does not forget them, or are dropped on restart: the founder decides (I suggest dropped; the person sees "not made" and asks again).
2. **Part sizes**: first part of an ask 60 s, then 300 s (about 16 s on this PC) so the bar moves every 15 to 20 s; keep 600 s for "the whole file". Small (a constant and `part_size`).
3. **Progress per ask**: `heard_percent` should count only the asked range; add `seconds_left` from `words_speed` (the last part's audio seconds per wall second, already measured) = unheard seconds in the ask / speed. Fill `Job.seconds_left` for the sheet pass too (from sheets written / elapsed). `jobs()` gets a title "Getting words, 0:30:00 to 1:00:00 of xqcTest.mp4". Small to medium (work.rs `jobs`, `words_status`, `WordsStatus::Working { percent, from, to, seconds_left }` in messages, which every crate sees).
4. **Words status for "not asked"**: add `WordsStatus::NotMade` shown as "Words: not made. Get them" (not "No words"). Page text in ui/panels left/say.rs and media.rs. Small.
5. **The person's controls**: `Request::WriteDownWords { media, range: Option<Span> }`. Right-click on a file: "Get the words (whole file, about 28 min)" with the time from `words_speed` (or the 19x measured number before the first part); on the timeline (clip, stretch or raw footage selection): "Get the words for this". The Words tab, when the stretch has none, shows one button "Get the words for this stretch, about 1.5 min". It must not erase words already made (today `write_down_words` calls `forget_speech`: keep that only as "Listen again"). A "Stop" next to the progress: clears the asks, kills the running part (parts are short). Medium (messages, engine/answer.rs, media/lib.rs, three page places).
6. **What breaks without words (c):**
   - `check.rs` (lines 239 to 264, 515 to 554) reads `library.speech` to warn about a cut through a word or through a sentence. With no words it finds nothing and says nothing: a silent false "all good". Fix: say "not checked, no words for this stretch" or ask for them. Medium; this is the risky one.
   - `captions.rs` and `review.rs` use `shown_words`: no words means no captions on the screen or in the export, silently. The export (and its preview copies, whose cache key already includes the heard spans, previews.rs line 315) must warn "captions are on but words are missing for minute X to Y" and offer to get them first. Medium.
   - `pauses.rs` (cut pauses) needs words and quiet spans. `quiet` comes from the loudness file (`ears.quiet_spans`), not Whisper, but `plan` is built on words. Needs the stretch's words. Small once asks exist.
   - Claude's host: `words(m, from, to)` (host.rs line 560), `find` by words (line 606, whole file), `fix_words` (line 765, whole file), `t.add` by spoken words without `near` (edits.rs line 836, whole file) would each silently ask for the whole 8.5 h. They must instead search what is heard, say "searched 0:00 to 0:30 only", and `t.add` by words must name `near` or a time. `fix_words` stores a fix on the media (`word_fixes`), so I expect later words get it too (not verified). Medium, in crates/claude.
   - Claude's `outline(m)` and the loudness view (`ears`, from the sound pass) do not need Whisper, so Claude can pick a stretch without words. This is why the sound pass must stay automatic.
   - `project()` text says "words: not yet". Change to "words: not made (words(m, from, to) makes them, about 95 s for 30 minutes)" and list which stretches are made. Small.
7. **When the stretch has no words, what Claude's call does.** Keep today's flow, which is right: the script asks, `need_words` registers the ask, the door waits (`wait_for_words`, at most `ANSWER_WITHIN` 200 s per call), and runs the script again when ready. At 19x a 40 minute read (the longest allowed) takes about 126 s, a 30 minute stretch about 95 s, both inside 200 s on this PC. If it takes longer (slower card, a long ask) the call returns `words_not_ready` with: "Getting the words of 0:30:00 to 1:00:00 of X: 62% (part 3 of 5), about 40 s left. It carries on by itself; run the same script again." That needs the percent to be the ask's, not the file's (item 3). The ask stays registered when the call times out (it already stays: only success clears it), and Claude's `words()` must also refuse when the ask is for more than 40 minutes in one go, as today. Small to medium.
8. **Whether the rest of the file carries on quietly after the first stretch** (the founder decides). Options:
   - **Only on request.** Simple, honest, nothing runs that the person did not ask for. Cost: each new stretch waits about 95 s (30 min) the first time Claude reaches it.
   - **One stretch ahead while Claude is working** (the next 30 minutes after the one it just asked for, labelled "Getting words ahead, 0:30:00 to 1:00:00"), never the whole file, stops when Claude is done. This hides the 95 s wait. Cost: the GPU runs at 100% while the person may be streaming, gaming or exporting with NVENC on the same card.
   - **Whole file quietly.** What happens today. Not recommended: 28 minutes of GPU for a 8.5 h file, most of which may never be read.
   I recommend "only on request" as the default, with a visible "Get all the words" button and the one-stretch-ahead as a setting (off by default), because the founder's reason is that a person must never wonder why the GPU is busy. If the founder wants Claude to be quicker, turn the one-stretch-ahead on only while Claude is actively working a video.

### Files to change and size

| File | Change | Size |
|---|---|---|
| crates/media/src/hear.rs | asks list, no default target, part size, ask-based progress | medium |
| crates/media/src/work.rs | `Shared` asks field, `words_status`, `jobs` (title, percent for the ask, seconds_left) | medium |
| crates/media/src/lib.rs | `write_down_words(range)`, `wait_for_words` uses the list, no `forget_speech` unless "listen again", stop | medium |
| crates/messages (state.rs, request.rs) | `WordsStatus::NotMade`, `Working { from, to, seconds_left }`, `WriteDownWords { range }` | small, but every crate rebuilds |
| crates/engine/src/answer.rs | pass the range | small |
| crates/claude/src/host.rs, edits.rs | no whole-file asks; `project()` text; message with per-stretch percent and time left | medium |
| crates/core/src/check.rs, captions.rs, review.rs | "not checked" and "words missing" instead of silence | medium |
| crates/media/src/export.rs | warn or get words before an export that has captions on | small to medium |
| ui/panels left (say.rs, media.rs), timeline menu | "Get the words" buttons, new status text, Stop | medium |
| crates/media tests (real.rs, faults.rs), claude tests, core tests | change tests that expect automatic words | medium |

## 7. Ranked fixes for the import time itself

Gains are for this 8.5 h file. "Sure" is how sure I am of the number.

| Rank | Fix | Saves | Sure | Size |
|---|---|---|---|---|
| 1 | **Words only on request, for the stretch asked** (section 6). The import then ends when the sheets end. | Import: 29 min to about 3.5 min of background work; the 28.5 min of GPU never starts unless asked. Claude's first stretch: 0 to 30 min words in about 95 s after the ask (m rate) | high (rate measured) | medium |
| 2 | **Sheet pass in parallel pieces**, like the sound pass already does (say 8 ffmpegs, each with `-ss`/`-t` on its own range, each writing its own numbered sheets). The one ffmpeg uses 1 core of 20 at 61 MB/s: it is CPU-decode bound, not disk bound. | 3 min 25 s to about 30 to 45 s | medium to high (20 cores idle, disk gives about 290 MB/s in the sound pass) | small to medium |
| 3 | **Honest progress**: sheets counted from the folder (140 of 309), each part shown with its own words ("Pictures 140 of 309, about 1 min left"), `seconds_left` for every media job, a bar that is a real fraction. | 0 min, but the bar never sits still; this is the founder's complaint | high | small |
| 4 | **Lazy sheets**: make only the sheets for the part on screen, nearest the playhead first (the page already says where it is looking, `LookingAt`), the rest in the background or only when zoomed out. First pictures within 1 s. | pictures visible at once, instead of 3.4 min | medium | medium (the a4c26c5 bug lives here: sheets asked for that do not exist yet; needs care) |
| 5 | **Hardware decode for the sheet pass** (`-hwaccel cuda` with key frames only). NVDEC makes decode nearly free, so the pass is limited by reading the file: about 45 s (290 MB/s, m) or 15 to 25 s on a fast NVMe. Whether `-skip_frame nokey` works well with the card's decoder must be tested. | 3.4 min to under 1 min | low to medium | small to try, unknown if it works |
| 6 | **One read of the file for sound and pictures**: each range ffmpeg writes its 16 kHz audio and its sheets together. | one of the two 12.6 GB reads: 20 to 40 s | medium | medium |
| 7 | **Whisper settings on the RTX card**: `-bs 1 -bo 1` is only used without a GPU. On a GPU the default beam of 5 is used, which is slower; try beam 1 and fewer candidates and compare words on a known part. Also keep the model loaded between parts (a server, or 1 process for several parts) to save the 1.6 GB load per part, and run two parts at once if the card has room (GPU % is not "full", 4.8 GB of 12 used). | 28.5 min to maybe 15 to 20 min if the whole file is ever wanted; for a 30 min stretch 95 s to about 60 s | low to medium (not measured; beam 1 may cost accuracy) | small (flags) to big (server) |
| 8 | **Whisper reads only its part** of `audio16k.s16` (seek instead of reading all 989 MB for each of 52 parts), and writes the words json with an append or per-range files instead of rewriting a growing 30 MB file each part. | seconds, 50 GB less memory copying | high but small | small |
| 9 | **No preview copy when the original plays**: already so (no `pieces` folder here). Keep it. If the original is "Slowly", pieces near the playhead are made first with NVENC; not measured here. | already 0 | | none |
| 10 | **Skip the facts pass** until captions matter (13 s, 12 seeks). | 13 s of one ffmpeg thread | high | small |

Small changes (hours): 3, 8, 10, the flags in 7, the text parts of 1. Medium: 1 (the logic), 2, 4, 6. Big: a loaded Whisper server, and anything that changes how pictures are asked for (4 done fully).

## 8. Open questions for the founder
- Words only on request, or one stretch ahead while Claude works? (section 6, item 8)
- Do asks survive a restart? Suggested: no.
- Should an export with captions on get the missing words by itself, or stop and ask? Suggested: stop, say which minutes, one button.
- I could not see the window: whether the video plays at once and which "plays" answer the page gave was not observed. Worth one look by the tester by hand.

## 9. After: what was built on branch player-import (17 December)

Built: words only on request (asks list, per-ask percent and time left, "Get the words" in the Words tab and the file menu, warnings in check() and the export window, Claude's tools use only the words that exist), picture sheets in 6 parallel ranges, and counts with time left for every part of getting a file ready.

### Sheets, measured on the real VOD (read only, output in scratchpad/editor/import-check, nothing else running, CPU about 8%)

| | Before (one ffmpeg) | After (6 ffmpegs, one thread each) |
|---|---|---|
| Wall time | 184 s (3 min 4 s; the founder's own run in the app was 3 min 25 s while the sound pass ran beside it) | **32 s** |
| Sheets | 309 | 309, every one the same size as the single pass (309 of 309) |
| Threads | 1 | 6 (the app also runs the 3 sound ffmpegs beside it, so 9 at most) |
| Speed | 168x real time | 960x real time |

Gain: **5.7x**, 2 min 30 s saved. The single pass is CPU-bound (208 CPU seconds in the app), so a warm file cache does not explain the gain; the file was probably partly cached for the second run, which can only make "after" look a little better (not measured cold).

A first try without a limit on the number of sheets in each range made one sheet wrong (the range before wrote one extra sheet over the first sheet of the next). Each range now stops after exactly its own sheets (`-frames:v`), and a test looks for it.

### Import time now (estimate, from the measured parts)

| Step | Before | After |
|---|---|---|
| Sound pass | 44 s | 44 s |
| Sheets | 205 s (beside the sound pass) | about 35 s |
| Words | 28.5 min on the GPU, nobody asked | 0 until asked; 0:00 to 30:00 about 95 s after the ask, the first minute about 15 s |
| Getting ready bar | 50% for 2 min 40 s, then 100% | moves every second: "Sound of stream.mp4: 12 of 515 min", "Pictures of stream.mp4: 140 of 309 sheets", each with percent and about how long is left |

Import is done in about 1 minute (sound pass 44 s, sheets in parallel beside it, facts 13 s). The GPU is idle until someone asks for words.

### Not done
- No "work ahead" setting (the founder has not decided). A Stop button for a words ask. Asking from the timeline for a chosen stretch (the Words tab asks for the footage of the open edit, or the whole file). Hardware decode for sheets and Whisper flags for the RTX card are untried.
- Not seen in a page: no release build was made (the integrator builds). Everything is checked by tests, clippy native and wasm.
- Four tests in media/tests/real.rs, `sounds::every_sound_is_listed_and_exists`, `the_model_message_names_a_real_folder_without_dots` and `the_two_guides_are_the_words_of_the_plan` fail in this worktree because they need untracked files (sounds, the speech model, bed_light_ragtime.wav) at paths outside it. They do not touch the changed code.

## 10. Memory (17 December, after the founder saw a lot of memory under "Editor")

### What the four whispers were
They were mine, not the app's. rel-next starts words by itself when a project with a file in it opens. While testing the black screen I started and restarted dev engines (rel-next's `editor-dev-claude.exe`, each with its own project folder) and killed each engine without its children. Every restart began a new Whisper (and a sheet ffmpeg) before my "pause" request arrived. Evidence:
- The part files in my test project are named after the engine that made them: `part.wav.37168-0.part` and `part.wav.38812-0.part` in `scratchpad/editor/play-check/home3/.../words/`, and the parents of the orphaned whisper-cli.exe processes were 37168, 38812, 21860, 14292 and 19244: all my engines (now dead).
- The founder's project (`show-home/New project`) was not written to after 15:41:10 (the words file `m2.json` was finished then); nothing between 16:35 and 16:50, and editor.log has no line after 23:20 UTC. The founder's own app ran no Whisper in that time.
- One app has exactly one Whisper thread (`whisper_thread`, one per project opened), so one app alone can never run two. Nothing stopped two apps, two projects' engines, or a leftover process from doing it: the limit was in the thread, not on the computer.
I stopped all of them by process id. The one whisper-cli still listed afterwards belonged to the integrator's rel-4 engine.

### Why one Whisper is big (measured and estimated)
Command line: `-m turbo.bin -dtw large.v3.turbo -nfa -ojf -np -l auto --carry-initial-prompt`, no `-t`, `-bs`, `-bo`, `-fa`, `-ng` (so: whisper.cpp defaults, GPU on, 4 threads, beam 5, flash attention on in current builds). The model file is 574 MB, but the process also maps the CUDA libraries (ggml-cuda.dll 681 MB, cublasLt 474 MB, cublas 100 MB, nvrtc 45 MB: 1.3 GB on disk, mapped into the process), its CUDA context, the compute buffers, and the DTW alignment memory, and keeps the part's wave and text. Working set measured 0.74 to 0.81 GB; private commit 2.3 GB (Task Manager, reported); GPU memory 4.8 GB with desktop included (nvidia-smi). Four at once is 3.2 GB of working set, 9 GB of commit and about 19 GB of video memory, which does not fit a 12 GB card: they fight over it.

### Budget
| Part | Idle | Importing | Words | Playing | Exporting |
|---|---|---|---|---|---|
| Editor (engine) process | 82 MB (measured) | + 1 GB spike per Whisper part on an 8 h file (read the whole 989 MB 16 kHz file: fixed now) | about 20 to 40 MB for the words (estimate) | sound pieces are read in small pieces (estimate under 50 MB) | estimate under 100 MB |
| WebView2 (page, GPU, browser) | 391 MB (measured) | sheets decoded in the page: 0.4 MB each, up to 128 MB for 309 (estimate; now capped at about 100 MB) | list of words, small | each video element 50 to 150 MB (estimate), one direct, a few spare | page idle |
| ffmpeg | none | sound pass 3 programs (about 100 MB each, estimate) + sheets 1 to 6 programs at about 160 MB each at 720p, about 280 MB at 1080p, about 940 MB at 4K (720p measured 158 MB, the rest estimated) | none | 1 short ffmpeg per 60 s of sound (estimate 50 MB) | 1 to 2 programs, 300 to 800 MB (estimate) |
| whisper-cli | none | none (no longer starts by itself) | 1 only: 0.8 GB working set, 2.3 GB commit, 4.8 GB video memory | none | none |
| Disk, not memory | 0 | 989 MB audio + 7 MB sheets for 8.5 h | 12 MB words | "playing sound capped at 691 MB" is disk (60 parts of 11.5 MB in the project's cache), not RAM | the exported file |
The founder's idle total is 571 MB (measured): the app itself is modest. Everything big was Whisper and ffmpeg.

### Hard limits built (branch player-play)
- One Whisper on the whole computer (`crates/media/src/limits.rs`, used by `whisper_thread` in `hear.rs`): an in-program flag plus a lock file `editor-whisper.lock` in the temp folder, opened exclusively on Windows (the lock goes by itself if the program dies), so two projects, two apps or a restart cannot start a second. A second waits and tries again every second. Tested.
- Whisper runs at below-normal priority, so a game or the editor's own picture comes first on the processor.
- Sheet programs: `sheet_programs(most, cores, free_memory, width, height)`: at most 6, at most half the cores, together at most a quarter of the free memory, never fewer than one. Free memory is read from Windows (`GlobalMemoryStatusEx`) or from `EDITOR_MEMORY_MB` for a person with a small computer. 16 GB free at 720p: 6 programs; 400 MB free: 1; 4K at 3 GB free: fewer than 720p. Tested.
- Whisper reads only the part it listens to (was: the whole file for each part).
- The page keeps at most 250 decoded sheets (about 100 MB) and drops the older steps of a growing wave (they were never freed: up to 100 steps of up to 3 MB while the sound pass runs).

### Tunable, not changed
Whisper flags: `-t` threads (default 4), `-bs`/`-bo` beam and candidates (5 by default on the card: 1 is several times faster and a little less careful), `-fa` flash attention, `-ng` no graphics card, `-mc` context. The card cannot be limited by a percentage from a program; what can be set: one Whisper at a time (done), smaller parts (300 s on the card), a lower processor priority (done), and a pause while the person streams or exports (not built: needs a way to see that, for example the NVENC load from nvidia-smi).

### Not done
- A global cap on all ffmpeg programs (the sound pass still starts 3 beside the sheets), memory limits for export, and the page's video elements.
- Words work ahead and a Stop button are still not built.

## 11. Export fixes (slice P0, 18 December)

- **A stopped export ends as Cancelled.** The end state looked only at the list of cancelled jobs, not at "the app is stopping", and ignored an error with code `cancelled`; when the encoder's pipe closed, the job said Failed. Now both count (`export_thread`). Test: `a_stopped_export_ends_as_cancelled` (media/tests/sameness.rs).
- **1080p and 720p are a most.** `output_size` never goes above the footage unless `ExportOrder::upscale` is set (new, defaults to false; `t.export({upscale:true})` is for the Claude side). The footage is the file with most time used in the edit, not the first clip. A tall edit of wide footage is limited by the height of the footage. Same as video can now reach 2160. Tests: three in `export.rs`.
- **`Job::seconds_left` for exports** was already filled by `progress` (from the share done and the time spent); it was only missing for the first 2% and while the sound is mixed. Left as it is.
- **"The encoder stopped early" at 47% on the 8.5 h edit.** The message comes from one place: the pipe to ffmpeg closed, so ffmpeg itself ended before the pictures did. The job records are in memory only, and ffmpeg's own last words were thrown away (the error was returned before they were read), so the cause cannot be proved afterwards. What the files show: the test Claude's export ran at about 16:56 (its notes: "FAILED at 47%", jobs() showed it) on the 31:42 edit at 1080p from 720p footage (the old default); nobody stopped it, and a stop at that moment would have been reported as Cancelled only if the job was in the list of cancelled jobs, which a stop by the app or by Claude's `stop` is. The most likely causes, in order: ffmpeg was killed or starved (the machine was close to its memory limit from about 16:40 to 16:50 because of the Whisper processes I left behind, and the card was busy with the integrator's Whisper), the card's encoder refused a session, or ffmpeg died on an input it did not like. **Fixed so that it can be told next time:** the failure now carries ffmpeg's exit code and its last lines ("The encoder stopped early (exit 1): ..."). Not re-run, as asked.
