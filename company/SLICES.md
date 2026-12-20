# Slice by slice

The plan for the next build. PRODUCT_DECISIONS.md wins where they differ. Written 17 December 2026.

## What the person gets

1. They ask their own Claude for a video. Claude goes through the whole recording and lists moments. The person keeps some and drops some, in chat or in the app.
2. Claude edits one moment. It appears in the app. The person presses play, then says "good" or what to change.
3. When all are good, Claude puts them in order and smooths the joins. The person watches the whole video, then it is exported.

"Just make it" works too: the same steps without stopping to ask.

They can close the chat, come back tomorrow in a new one, and carry on. The project remembers everything, not the chat.

## How it is stored (core)

A slice is a named part of one edit. It is not an edit of its own: everything sits on one timeline, so joining, undo, saving and export stay as they are.

- `SliceId(u32)`, shown to Claude as `s3`, from the project's one counter.
- `Timeline.slices: Vec<Slice>`, in playing order. `#[serde(default)]`, so old projects still open.
- `Slice { id, name, why, source: Option<(MediaId, Span)>, state, by_hand }`. `why` is one line, at most 200 characters. `source` is where the moment is in the recording.
- `SliceState`: `Idea` (listed, not chosen), `Kept` (chosen, not edited), `Draft` (has clips, waiting for the person), `Good` (the person approved it), `Dropped` (kept in the list, can come back).
- `Clip.slice: Option<SliceId>`, `#[serde(default)]`. Split, cut, freeze, bring back and shorten pauses hand it on. Clips of one slice always stay together on Main.
- A thing on top belongs to the slice of the clip it is tied to. Something tied to the timeline itself, such as music for the whole video, belongs to none.
- Commands: `AddSlices`, `ChangeSlice` (name, why, state), `MoveSlice` (takes its clips along), and a slice for `Insert`. Dropping a slice that has clips switches them off like any cut, and keeping it again brings them back. All can be undone and all show in "What Claude changed".

**Good means hands off.** A command by Claude that changes a `Good` slice, its clips or the things on them is refused with a plain message that says how to open it again. Allowed on a good slice: its place in the order, and a fade or early sound on its first or last clip, because joins need that. The person can change anything; a change by the person does not take `Good` away. A change by Claude to a slice it opened again makes it `Draft`.

## What Claude can do (claude crate)

Still two tools. New in `execute`:

- `guide("story")` and `guide("edit")`: the two texts below, word for word.
- `t.slices([{name, why, m, from, to, near}])` lists moments as ideas. Words or times, like `t.add`. `t.slices()` gives one line each (id, name, state, length or where in the recording, why) and "6 of 12 good".
- `t.keep(["s1","s4"])`, `t.drop([...])`, `t.good("s3")`, `t.open_again("s3")`. The help says: `good` and `open_again` only when the person said so in chat.
- `t.add(m, {..., slice:"s3"})` puts footage in a slice. With no from and to it uses the slice's own source. A `Kept` or `Idea` slice becomes `Draft`.
- `t.order(["s4","s1",...])`.
- `t.check({slice:"s3"})` checks only that slice and gives **everything that will be heard, in full**, with a cut shown as `/`.
- `t.look({slice:"s3"})`: pictures at the start, the middle, each effect and the end, at most six.
- `t.show("s3")` makes the small preview, puts the slice in front of the person in the app, and waits until it can be played. It never starts playing by itself. `t.show()` does the same for the whole video.
- `project()` also says what the person is watching: `watching: s3 "McDonald's", stopped at 0:12, on the words "eighty chicken nuggets"`, and the next step: `next: s5 is kept and not edited yet`. That is how "this one" and "fix this" work, and how a new chat picks up the job.

**Reading all of it.** The app remembers which stretches of each recording Claude has read with `words` (per project, saved). `t.slices([...])` answers with what was not read: `not read yet: 0:40:00 to 1:20:00. Good moments may be there.` It is a nudge, never a refusal. A `words` call may cover 40 minutes as now.

The text for `execute` starts with: for a new job call `guide("story")` first, and `guide("edit")` before the first cut. The whole description stays under 1,100 tokens and 10,000 bytes. Keep `search` read only.

### guide("story")

```
STORY: choosing the moments
1. Do not ask what you can assume. No length, place or mood given? Choose what suits the recording, say it in one line, go on.
2. Go through the whole recording with words(), start to end, before you choose anything. The outline alone hides the best parts.
3. A moment is a setup, a payoff (a laugh, a reveal, an answer, a fail) and a breath after it. A stranger who never saw the recording must get it. If it needs explaining, it is not a moment, or it starts too late.
4. Watch for things that come back: the same joke, object, name or mistake. The second time is funnier. Keep both.
5. List about half again as many as the video needs, with t.slices([...]). Name each the way a friend would ("the 80 nuggets order"), and give why in one line. Mark the ones you are unsure of: you read words, you cannot hear tone.
6. Give the person the list in chat, best first, short. Ask which to keep, and whether a favourite is missing. Then stop and wait. If they said "just make it", choose yourself and go on.
7. Order: open with one that is strong at once and needs no setup, so the first payoff comes within about 10 seconds. Mix long and short, loud and quiet. Put a returning joke after its first time. Keep one of the best for last, and end on a finished line.
```

### guide("edit")

```
EDIT: one slice at a time
1. Put the moment in, then read all of t.check({slice}).heard. For each line ask: does the payoff need this? If not, leave it out. Side topics, repeats, filler and chat replies go first.
2. Never cut the setup. Never shorten the silence right before a punchline. Cut only between finished sentences.
3. Start as late as a stranger can still follow. End right after the payoff, on a whole sentence, with a short breath. Never end on a name or the start of the next thought.
4. Look at the picture at the start, the payoff and the end. Words already printed on it must not be cut in half by a zoom or a reframe.
5. Effects: none to three in a slice, each for one reason. A slow push in builds up to a line. A snap zoom or a sound lands on the turn, after the words, never over them. A label only if the joke is lost without it. Unsure? Leave it out.
6. Fix what check() says, then t.show(slice). Tell the person in two sentences what you did and what you are unsure of. Ask: good, or change something? Then stop and wait.
7. "This", "here" and "this one" mean what project() says they are watching. Change only what they asked for, only in that slice, and show it again.
8. They said good: t.good(slice), then the next one. Never touch a good one unless they ask.
9. All good: order them, smooth the joins, check the whole video, t.show(). Export when the person says so. With "just make it", go through all of it without stopping, and export at the end.
```

## What check() must catch now

1. The first or last line of a slice or of the video is not a whole sentence, or the last sentence is a fragment of one or two words after a finished one ("...out of a stall again? Chat.").
2. A reframe or zoom cuts through words printed on the picture. `Facts::words_on_picture` knows where they are.
3. Every warning names things the way a person would: the slice's name and the label's text, with the id behind it. Never only `i24`.

## Watching (media, engine)

- An export order can take a stretch of the edit. `t.show` uses it with `ExportSize::Preview`.
- Previews are kept by a fingerprint of everything that shows in that stretch, so an unchanged slice is never made twice and an old one is never shown as new. They live in the cache, count towards its limit, and are not listed under finished videos.
- A 30 second slice should be ready in under 10 seconds on this computer.
- The page tells the engine what is being watched and where it is stopped. The engine keeps it in memory for `project()`.
- The normal export is 1080p on the short side by default, also when the recording is smaller. Scale with a good filter (lanczos). `t.export({size:"source"})` keeps the recording's size.

## The window (ui/simple)

A new part, "Your video", above the list of changes. Use the approved look and the ui kit; the mock is in company/design/mock.

- One row per slice, in order: name, why, length, and its state in words ("Not picked yet", "Next", "Ready to watch", "Good"). At the top: "6 of 12 good".
- An idea has Keep and Drop. A draft has Play, Good, and "Not yet", which only opens a line saying: tell Claude what to change, it knows which one you are watching. A good one can be opened again. Dropped ones are folded away and can come back.
- Rows can be dragged into another order, and moved with the keyboard.
- "Play it all" and "Export" at the end.
- A slice being made shows that it is being made. After a change the old picture is never shown as the new one.
- **Nothing ever plays by itself.** Remove every `autoplay` in the page. Only a press on Play by the person starts sound.

## Access instead of credits (bridge, crates/claude/src/bridge)

- An account has access until a date, or it does not. `permit` at the start of an export asks only that. No counting, no charging, no refunds of credits.
- `FREE_VIDEOS`, default 1: an account without access may still export that many different edits. Exporting the same edit again is free. Looking, editing and previews are always free.
- At most 2 computers for one account at a time (`MAX_COMPUTERS`).
- The person is told in plain words when access is missing. Tool descriptions never mention buying or prices.
- Existing databases move over without losing people or computers.
- Sign-in comes after this and is not part of it.

## Rules for everyone

- **No sound.** Never play a video or sound out loud. Browsers run headless with `--mute-audio`. Check sound with measurements.
- Easy on the computer: one heavy job at a time, `jobs = 4`.
- Nothing goes online. No accounts, no installs, no downloads.
- The person's recording is only ever read.
