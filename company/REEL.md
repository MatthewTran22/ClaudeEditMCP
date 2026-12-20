# The real editor: reel on the left, raw footage on the right

Written 17 December 2026 after the founder corrected us. It wins over SLICES.md and ARCHITECTURE.md; PRODUCT_DECISIONS.md wins over it.

## What the founder wants

The desktop app (Tauri) opens the full editor he approved: `design/mock` (editing.png, working.png, review.png, export.png, empty.png). Not a plain page, not a browser tab.

On its timeline:
- **Left: the reel.** The clips Claude or the person snipped so far. It plays as one video.
- **Right: the raw footage** that nobody edited yet, on the same timeline, directly after the reel.
- Claude works through the recording from the start, one stretch at a time ("minute 0 to 30"). The reel grows, the raw part shrinks, until nothing raw is left.

## How it is stored

`Timeline.raw: Vec<RawPart>`, `RawPart { media, span }`, `#[serde(default)]`. It is **not** part of `main`. So the length of the video, playing the reel, checks, previews and export are the reel alone and need no exceptions.

- A video or sound recording of 10 minutes or more that is put on the timeline of an empty edit becomes raw. Anything shorter becomes a normal clip. Either can be turned into the other from the right-click menu.
- `UseRaw { timeline, to }`: the raw part now starts at `to`. What came before it is used up. Undo brings it back. `to` may also go back, when the person wants a stretch done again.
- Nothing is lost: what was passed over stays in the recording, and can be put in the reel from the Words panel or by dragging.

## A stretch is a slice

We keep slices (SLICES.md, built and tested) and use one for each stretch: its name is "0:00 to 30:00", its source is that span, its clips are what was kept of it. `Good` locks that stretch against Claude. Progress is how far the raw part has moved. The list of moments to pick from is no longer the main way; Claude may still offer one when asked.

## On screen

- Main lane: the reel's clips as in the mock. Then a clear but quiet edge, then the raw footage: the same small pictures and wave, dimmed, with a dashed outline and the label "Not edited yet, 30:00 to 2:31:09". It starts exactly where the reel ends and moves when the reel gets longer or shorter.
- The ruler counts the video's time over the reel, and the recording's own time over the raw part.
- Raw footage at the reel's scale would be endless. "Fit" shows all of both: the reel gets at least 40 percent of the width, and the raw part is squeezed into the rest. Zoomed in, both are at the same scale.
- Above the Main lane a thin line shows the stretches, each with its name and a tick when good. Clicking one selects its clips. Its menu has "Good", "Open again" and "Do this stretch again".
- Play runs through the reel and stops at its end. It never runs on into the raw part. Clicking in the raw part plays the recording from there, with "Raw footage" over the picture.
- By hand: choose a stretch of raw footage by dragging over it, then "Add to reel" (key: E). It goes to the end of the reel or where it is dropped, and the raw part moves up to the end of what was chosen.
- What Claude just added is marked, as in review.png, until the person presses Keep all or says good.
- The time at the preview says "Reel 3:10" and, when there is some, "Raw 2:01:09 left".
- Export exports the reel. If raw footage is left, the export window says so in one line, and does not stop anyone.
- While Claude works, the person sees clips appear on the timeline.

## Through Claude

- `project()` says: `reel: 3:10 from 0:00 to 30:00 | raw: 30:00 to 2:31:09 not edited yet`, then what is watched, then the next step.
- `t.stretch({to:"30:00"})` starts the next stretch at the beginning of the raw part and gives its slice id. With a length instead: `{minutes:30}`. `t.add(m, {..., slice})` adds to it as now. `t.done(slice)` moves the raw part up, and shows the reel in the app, stopped at the start of what is new.
- The app's timeline follows by itself. No preview file has to be made first: the editor plays the timeline directly.
- Reading: a stretch must be read whole with `words()` before `t.done`. If not, the answer says what was not read.

### guide("story"), replaces the old text

```
STORY: turning a long recording into one reel, stretch by stretch
1. Do not ask what you can assume. "Make me a highlight video" is enough to start. Say in one line what you assume about mood and length.
2. Start with the first stretch of raw footage: 30 minutes, or what the person said. t.stretch({minutes:30}).
3. Read that whole stretch with words() before you choose anything.
4. Take what is good and leave the rest. Good is a setup, a payoff (a laugh, a reveal, an answer, a fail) and a breath after it, and a stranger must get it. A dull stretch may give one clip or none. Say so; never fill up.
5. Keep the order of the recording, unless the person asks for another. The reel must make sense from left to right, so leave in the one line that explains what comes next.
6. Watch for things that come back: the same joke, object, name or mistake. Keep the first time and the best later one. Remember them for the next stretches.
7. Edit it: guide("edit"). Then t.done(slice).
8. Tell the person in two or three short sentences what is in it and what you left out that they may miss. Ask: change something, or go on with the next stretch? Then stop and wait. If they said "just make it" or "do all of it", go on without stopping.
9. When nothing raw is left, look at the reel as a whole. Offer, do not just do it: a strong moment as a cold open at the start, and cuts where it drags. End on a finished line. Export when the person says so.
```

### guide("edit")

As in SLICES.md, with these lines changed: 6 says `t.done(slice)` instead of `t.show(slice)`; 8 says "They said good or go on: t.good(slice), then the next stretch"; 9 is left out.

## The rules that stay

No sound by itself, ever. Easy on the computer. The recording is only read. Nothing online. Nothing Claude does deletes for good.

## Done when

1. `editor.exe` opens its own window with the full editor, matching the mock at 1440x900 and 1100x700.
2. With the 2 h 31 min stream: it opens in a few seconds, scrolls and zooms smoothly, plays the reel with picture and sound together, and shows the raw part on the right.
3. A person can make a reel by hand from start to export without Claude.
4. A fresh Claude does three stretches through `execute`, with a change asked for in between, and each appears on the open timeline by itself.
