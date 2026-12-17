# Engine: making a 2.5 hour project fast

Measured 16 December 2026 on the founder's computer (i5-13600K, RTX 3060, 32 GB) with the real 2 h 31 min stream, plus 2 minute 1080p60 and 4K60 files made from it. **Other jobs were using the processor and graphics card at the same time**, so read times as "about", usually on the slow side. Test programs: `C:/Users/yourl/AppData/Local/Temp/edspike/engine` (`win` is the Tauri window). They are throwaway: do not copy them into the app. Their large test videos were deleted afterwards.

## Speed goals

| Goal | Measured | Verdict |
|---|---|---|
| Reopen a 2.5 h project in 2 s | Window ready 1.0 s, project with 16,539 words and 3,000 clips read in 22 ms, first picture 0.1 s | Should pass (parts added up, real app not built) |
| Click to picture in 150 ms | The stream: middle 17 ms, worst 50 ms. Preview pieces: worst 19 ms, or 33 ms when another piece must be opened | Pass with pieces |
| Same, large originals **without** a preview copy | 1080p60: middle 210, worst 429 ms. 4K60: middle 871, worst 1,410 ms | **Misses by up to 280 ms and 1.3 s** until the piece is made |
| Timeline at 60 a second | 3 lanes of 1,000 clips, waves and pictures, zooming: 0.5 ms to draw, worst 2.7 ms | Pass on canvas (drawn from JavaScript; Rust in the page not measured) |
| Play across cuts, no freeze | 40 cuts, worst gap 50 ms (normal is 33 ms), also with cuts of 0.3 s | Pass |
| New video usable in 5 s | Original opens in under 0.1 s. If it cannot play, first 10 s piece takes 0.4 to 1.5 s | Should pass (not run end to end) |
| Memory under 1.5 GB | Peak 670 MB for the window and its browser parts, with a 4K overlay playing | Pass for playing. Whisper and export not measured |

## 1. Playing

**Decision: two main players take turns, Rust mixes all sound, and the sound is the clock.**

- Both `<video>` players are muted. One plays; the other is already parked on the next clip's first frame.
- Start the waiting player 50 ms before the join, hidden, then swap which is on top. Without this early start the worst gap was 50 to 100 ms. With it, 50 ms or less.
- The page asks Rust for one second of finished sound at a time and keeps 1.5 s ready. Mixing three sounds took 4 to 9 ms per second of sound, worst 28 ms. None arrived late in about 10 minutes of playing.
- The picture stayed within about 60 ms of the sound, usually within 40. If it drifts past 80 ms, seek the player.
- So clicks at joins, volume, fades, and talking turned down are solved once, in Rust. Export uses the same mixer, so it sounds the same.
- Overlays are extra players and images on top, moved with CSS. A 4K overlay, moving text, zoom and shake together did not add dropped frames.
- A freeze frame is a paused player, and a speed change is `playbackRate` with the sound stretched by ffmpeg. **Neither was tested.**

**Serve media from a small server inside the app**, on 127.0.0.1 with a random port and a random key in every address. It serves media by id, never by path. Seeking took 17 ms against 39 ms through Tauri's own protocol, which also has to load each answer fully into memory. Tauri's way still meets the goal, so it is the fallback if a firewall objects.

Traps:
- Setting a player to the time it already has does nothing, and no event follows. Check first, or you wait forever.
- A file can say "ok" and show no picture. Test `videoWidth > 0`.

## 2. Files the window cannot play

Played here: H.264 in mp4, mov and mkv, 10-bit HEVC, VP9, AV1, and AC3 sound. **No picture:** ProRes and MPEG-4 part 2. HEVC depends on a Windows add-on, so never trust a list: try each file on import.

**Rule.** On import, load the file hidden, check there is a picture, and do five test jumps. Use the original directly if all take under 100 ms. Otherwise make a preview copy. The founder's stream needs none, which saves about 2 GB.

## 3. Preview copies, in pieces

**Decision: separate 10 second mp4 files, 540p, 30 frames, a full frame every half second, no sound.** The player already handles cuts, so the edge of a piece is just one more cut. There is no half-written file to play, and any piece can be made first.

| Source | One 10 s piece | 2.5 hours, 3 at a time |
|---|---|---|
| The stream, 360p | 0.4 s | 3.5 min |
| 1080p60 H.264 | 0.8 to 1.3 s | 14 min |
| 1080p60 HEVC 10-bit | 1.0 s | not measured |
| 4K60 H.264 | 1.5 s | not measured |

Decode on the processor: for H.264, decoding on the card took 2 to 3 times longer. Only HEVC gained (2.5 s against 5.6 s a minute). Five workers were barely faster than three. Use `h264_nvenc`, else `h264_mf`, which was about as fast.

Until its piece exists, show the original if it plays at all, even if jumps are slow.

## 4. The order of background work

One queue, three ffmpeg workers, one Whisper. A click, scroll or play reorders it; running jobs finish, since they are short.

1. What is under the playhead and the next 30 s.
2. What is visible on the timeline.
3. Footage used in clips.
4. The rest, from the start.

| Job | Piece | Cost |
|---|---|---|
| Sound for playing (48 kHz stereo) | 60 s | 0.14 s. Cut pieces match the whole file to the exact sample |
| Sound waves, whole video | one pass | 5 to 6 s, so no need for pieces: show it as it arrives |
| Small pictures, whole video | key frames only | 7 s for 1,790 pictures, one every 5 s |
| Small pictures, 1080p60 | 100 s | 1.1 s |
| One exact picture | 1 | 0.19 s |
| Words | 1 min at the playhead, then 10 min | 4.5 s, then about 26 to 33 s. The whole stream about 7 to 8 min |

Draw the timeline on **one canvas**, only what is visible. Make sound waves at several zoom levels in advance.

## 5. Cache

Beside the project, in `cache/<media id>/`. Safe to delete at any time.

| For 2.5 hours | Size |
|---|---|
| Preview pieces, only if needed | about 2 GB |
| Playing sound | 1.7 GB if all kept, so keep the 60 latest minutes: 0.7 GB |
| Whisper's sound | 290 MB, deleted after use |
| Small pictures | 6 MB |
| Sound waves | under 2 MB (calculated) |

- Name a piece after the file's size, its changed time, the settings and the piece number, so a changed file never shows old pictures.
- Write to a temporary name, then rename. Whatever has its final name is whole.
- Limit of 20 GB in total, changeable. Remove what was used longest ago, never from the open project's visible part.

## 6. Word times

Tested on 404 spoken words with known times, with the stream playing quietly behind.

| | Start error, middle / 9 in 10 | First word after a pause, 9 in 10 | Pause hidden inside words |
|---|---|---|---|
| The demo's way | 175 / 1,380 ms | 1,775 ms | 82 of 85 s |
| New way | 50 / 155 ms | 205 ms | 5 of 85 s |
| New way, clean sound | 50 / 125 ms | 10 ms | 0 |

**Decision:**
1. Run Whisper with `-dtw large.v3.turbo -nfa -ojf` and **without** `--vad`. With it, these times were 39 s wrong. Read `t_dtw`, not `offsets`. It was not slower.
2. These times are late by a steady amount: 190 ms on the test voice, about 100 ms on the stream. Measure it for each recording, at clear starts after a pause, and subtract it.
3. Measure loudness every 10 ms. Quiet is judged against the 12 s around it. Move word edges out of any quiet of 120 ms or more. All 16,539 words took 0.5 s.
4. If the sound is nearly level (loud music), leave the words alone and mark them "unsure", so Claude and captions know.

Keep the quiet stretches and the 10 ms loudness: they also answer "cut the pauses" and "how was it said".

**Risks:** the test voice was a computer's. Without its filter, Whisper may invent words over music. Drop words that sit wholly in quiet, and check this on the full stream.

## 7. Export

**Decision: ffmpeg decodes, our Rust program draws with `wgpu`, ffmpeg encodes.** One ffmpeg command doing everything managed 2.1 times real time, can only shake and zoom in whole pixels, and becomes unreadable with many lanes.

Test: 60 s, 40 cuts, moving zoom, video overlay, turning see-through picture. Output checked by eye and by frame count.

| Output | Speed against real time |
|---|---|
| 1080p30, RTX 3060 | 3.6 to 4.2 |
| Tall 1080x1920, RTX 3060 | 5.3 |
| 1080p30, Windows' own encoder | 3.1 to 3.7 |
| 1080p30, built-in Intel graphics | 4.1 |
| 1080p30 from a 1080p60 original | 1.9 |
| 1080p60 | 1.8 |

Drawing is never the slow part; decoding is. Cuts cost almost nothing if the next four decoders are already started.

**Fallback, in order:**
1. Graphics card.
2. Built-in graphics.
3. The same drawing in plain Rust on the processor: 17 ms a 1080p frame in a separate test, not yet joined to export.

Do **not** use Windows' software drawing: 3 frames a second.

For the encoder: try `h264_nvenc`, then `h264_mf`, with a one-frame test at start. Never depend on x264; it cannot ship with us.

Traps:
- State the colours **before** `-i` and leave out `-pix_fmt` after it. Otherwise ffmpeg quietly converts every frame: waiting on the encoder fell from 24 s to 2 s for that minute.
- A decoder can give one frame more than expected. Count frames, and read the rest away.
- Give frames to ffmpeg through stdin. A local socket was about half as fast.

## 8. One description, three ways to draw

The window (CSS), the card and the processor must show the same thing. So the core has **one function**: `layers_at(project, time)`. It returns a plain list: which media, which moment, centre, size, turn, see-through, crop. All easing, shake, pop and fades live there. It is plain Rust, so the page uses the same code. The three drawers only place rectangles.

Text is drawn to a picture in Rust once, and both window and export use it. **Not tested.** Nor is the blurred background for tall video.

## 9. Memory

- Never hold a whole file. Lanes pass frames through short queues (6 frames each).
- At most: two main players, and one player per overlay visible now or in the next 2 s. Empty `src` on the others, or they keep their memory.
- The page gets words and clips for the visible part only.

## Build these first
1. `layers_at`, and the piece queue.
2. The player with the sound mixer. **Try real phone files early**: uneven frame rate and sideways video were not tested.
3. Word times.
4. Export on the card, then the processor fallback, with a test that compares their pictures.
