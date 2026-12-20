# Product decisions

This document records the founder's decisions about the product, organised by topic. It takes precedence over every other document in this repository wherever they disagree (including `SPEC.md`, `ARCHITECTURE.md`, `CREATIVE.md`, `REEL.md` and `SLICES.md`).
Where a later decision replaced an earlier one, only the current rule is stated, with a short note on what it replaced. A dated change log is at the end.

## 1. What the product is

- A desktop video editor that a person's own Claude operates through MCP. The person uses their own Claude, on any plan including Free. There is no Claude chat inside the app, no Claude key of ours, and no place to paste a key.
- This is a real editor first. Claude is a fast pair of hands, not the only way in. What people buy is videos edited through their own Claude. The app is the free helper that does the work on their computer and the place to look and fix things by hand.
- Everything in the app that Claude needs comes before polish: project, media, `search` and `execute`, export, correct word times. If time runs short, hand-editing extras are cut first, never Claude's side.
- The editor is meant to be open source. The connection to Claude (search, execute, the local MCP address and, later, the outgoing connection) is a separate part. Everything for Claude lives in its own crate that the editor does not depend on and builds without.
- Built for long footage from the start: 2.5 hours must feel as quick as 2 minutes. There is no length limit.
- Speech to text runs on the person's computer with Whisper. Nothing is sent anywhere by the app itself.
- Look: pleasing to the eye, with the feel of a normal video editor, in the family of CapCut but not a copy of it. The first demo's look was rejected as unattractive. The look in `design/mock` is approved (17 December): build the front end to match it closely and do not redesign it. One fix: when a video already has words on screen, the editor notices and leaves its own captions off.

### Not built in this version
- Accounts, sign-in, the cloud server, the website, payments, prices, usage limits, installers, code signing and updates. The app opens straight to the editor and works fully offline.
- No half-built hooks for these. The core is kept separate from the window so they can be added later.
- Not decided yet: the price, and how people try the product before paying.

## 2. Privacy and safety rules

Assume a stranger is sending the commands.

### Access
- A link alone is never enough. The first time a new Claude connection uses a link, the app asks the person: "A new Claude wants to use your editor. Allow?" Nothing runs until they say yes on the computer. They can see what is connected, remove it, and get a new link in one click.
- Claude's side can only run the editor's own commands on media the person added. It can never open other files, run programs, read the clipboard or see the screen. No command may take a file path.
- The app shows when Claude is working, and has a Stop button.
- Videos never leave the computer. Only commands, words and small pictures pass through the connection.

### Nothing from Claude's side can destroy anything
- The person's original files are only ever read. No part of the app changes, moves or deletes them, whoever asks.
- Claude has no command that permanently deletes. Removing a clip, an edit or a finished video moves it to the project's own bin, kept 30 days, and only the person can empty it, in the app. The demo's delete command removed finished clips for good and is not to be copied.
- Every change from Claude is an undo step that survives closing the app. "Put everything back to before this Claude connected" is one click.
- A new finished video never overwrites an older one.
- Limits so nobody can fill the disk or flood the machine: a cap on videos per hour that the person can raise, and a stop when the disk runs low. (An earlier wording tied the cap to credits; see section 4.)

## 3. How Claude connects

### Two tools
Decided after Cloudflare's "Code Mode"; this replaces the longer tool list in `SPEC.md` section 7.
- `search`: find what the editor can do, with short examples.
- `execute`: run a small script against the open project that can do many steps in one go: search words, choose, cut, place media, zoom, add sounds, check, export.
- Why: cheaper for creators, and a reason to choose this editor. Measured on the 5-clip job in the demo: tool descriptions about 1,300 tokens, reading the stream about 25,000, and 12 rounds that each go over everything again. The saving must therefore come mostly from fewer rounds and from filtering inside the script, not from shorter descriptions.
- The most common commands belong in the description of `execute`, so a simple job needs no search first.
- Results are short by default. A script returns only what it asks for. Pictures only when asked.
- A script runs in a sandbox inside the app: no files, no internet, no other programs, with time and memory limits. One script is one undo step, and if it fails halfway nothing is changed.
- The app reads and writes the person's files. Claude chat itself cannot open them, so a script names media by its id in the project.
- The same commands also work from a command line, for Claude Code and for testing.
- Every command is kept in one list that the window, the script and the command line all share.
- `TOOLS_TEST.md` holds measured results of this approach against separate tools.

### Working live on the open project
- Claude works on the same project the person has open, live, and every Claude change is one undo step.
- Learn from the demo's tools in `editor/src`: reading words in compact chunks, cutting by first and last words, searching, small picture sheets only when needed, slow work in the background, several finished clips from one long video.
- Keep it cheap. Finding and cutting 5 clips from a 2.5 hour stream cost about 40,000 tokens on top of start-up, and must not go above that. Someone on Claude's Free plan has little to spend, so cheap in tokens matters even more.
- The customer's Claude usage limit is between them and Claude. It is not our cost, and it is not a reason to hold back quality or features.

### Claude on the web, and the bridge
- Most people will use Claude on the web, not the desktop app. Claude on the web cannot reach a computer, so a small server of ours sits between them: Claude calls the server, and the app keeps an outgoing connection open to it. The app connects out, so nothing on a customer's computer is open to the internet. The server is built separately.
- In this build, the Claude crate's way of receiving a script is kept separate from running it, so the same code can take scripts from the local address now and from the outgoing connection later.
- For this build: no accounts or server yet. Claude reaches the app through a local MCP address, for testing.
- Every script from Claude goes through one door in the Claude crate (where an access check can be added later). It records, for each script, what was done and how many seconds of video were read, changed and exported. A script that fails must be easy to recognise there.
- Each call from the web must answer within 240 seconds, so slow work runs in the background and a script can wait for it in a later call.
- Assets are added in the app, not in the chat: files attached to a Claude chat do not reach us. Claude sees them in the media list by name, kind, length and a small picture.
- The bridge between Claude and the app is built separately in the folder `bridge`. Its `PROTOCOL.md` is how the app connects.
- The bridge's server part is its own program. Its `helper` folder is the app's side of the connection, already written and tested. The app takes that code over as it is; nobody writes a second version. Once the app has it, `helper` is kept only for testing the server.
- One engineer owns both ends: Claude's tools in the app, and the connection taken from `helper`. After the bridge has been attacked and fixed there is no separate bridge crew; what is left (sign-in and access) goes to the developer team.
- The bridge's server part runs on Vercel, as a serverless architecture, for now. The plan is `VERCEL.md`. Nothing goes online without the founder's approval.
- Later: a small preview of the finished video inside the Claude chat. Export must therefore be able to make a small, short preview file quickly.

### Windowless operation
- The app must do Claude's work with its window closed, from the tray, and open the window when the person asks. Claude can tell whether the window is open.
- If no project is open, Claude can start one, and is told plainly when there are no files in it yet.

## 4. Hosting and sign-in

- **One public address, no personal links.** Personal MCP links were rejected: anything secret in an address gets leaked. Everybody adds the same public address to their AI. Adding it opens our sign-in page (OAuth, as Claude's connectors support). The AI's own servers keep the resulting key. The person never sees it, and it never appears in a chat. The app signs in to the same account, and the bridge matches the two by account.
- The first use from a new connection still needs "Allow" in the app. Connections can be seen and removed there and on the website.
- The personal links in the first bridge are only for testing on one computer. They must not go online. Sign-in is the next thing to build after the bridge works. Launch needs real sign-in, with one address for everybody and no secret in it.

### How it makes money
- Current decision (17 December): people pay for **access** to the Claude connection. There are no credits, and nothing is counted or charged per video. The bridge only has to answer one question: does this account have access right now? This replaces every earlier mention of credits, in this document and in `SPEC.md`.
- Why it fits: the person's own Claude does the thinking and their own computer does the work, so one more video costs almost nothing.
- Editing by hand is free.
- What it replaced: the same day's first plan was credits bought from us, in the way Higgsfield sells credits, with a credit check at the single script door and a failed script never costing credits. The bridge code still counts credits and has not been changed yet. The per-script record in section 3 stays, because it is still useful for deciding what access should cost.
- Not decided yet: the price, and how people try the product before paying.

## 5. What Claude may and may not do

- Claude may use the editor's own commands on media the person added (see section 2 for the limits).
- Claude never exports unless the person asks. Claude can start an export and must be able to stop one.
- Claude never makes a second edit to try something. It changes the one edit, and the person goes back with undo and the history (see section 6).
- Claude cannot tell how a line was delivered (tone, timing, emphasis). It should say so, offer a few choices where it is unsure, and make swapping one quick.
- Claude warns when an edit will feel choppy (see "Cuts that feel natural" in section 6).
- **One person, one Claude chat.** One person with one Claude chat does everything. There are no crews. The main test prompt is a casual one: "I have these videos, images and sounds in my project, make me a highlight video". The same Claude picks the story and does the edit. Only two roles exist, story editor and video editor, and one Claude does both. The person is the reviewer.
- **Working slice by slice.** People mostly work through a video stretch by stretch, not in one go: the recording lies on the timeline, Claude works through it from the start, one stretch at a time (for example minute 0 to 30), and the person watches and asks for changes. What it has done is one highlight reel on the left, snipped together and playable as one video. To the right of it, on the same timeline, is the rest of the raw footage not yet edited. The person watches the reel so far in the real editor, asks for changes, and Claude goes on with the next stretch. This replaces the "list of moments to pick from" in `SLICES.md` as the main way of working. It needs the timeline screen that was on hold.
- Proposed to the founder, not built yet: Claude lists moments, the person picks, each moment is edited and watched as its own named piece, then they are joined and exported; approved pieces stay put; the app remembers progress across chats; "this one" means the piece being watched; the story and editing know-how live inside our tool, so a one-line request is enough.
- Judging, polishing and choosing extra sounds is up to the person. The check command stays but small: what will be heard, pictures at the joins, and the few warnings that matter. It is built last.

### The acceptance test
The highlight video `highlight/best-of.mp4` was made with custom code and ffmpeg, so it did not test the product. The real test:

A fresh Claude with only `search` and `execute`, with no shell, no code of its own outside `execute` and no ffmpeg, remakes a video like `highlight/best-of.mp4` from the same stream. The plan is in `highlight/make.py`, which shows every cut, zoom, sound and label needed. An AI tester runs this test, and whatever it cannot do is a bug.

So `execute` must be able to:
- build one video out of many moments, in any order, and trim, move and remove each one by its id;
- zoom to the face, a point or a box, at a word or a time, with easing;
- freeze, speed up, slow down, fade, go black or black and white, and join moments with a simple transition;
- add, move and remove text and labels, with a style and a way in and out;
- add sounds and music at a word or a time, set their volume, and lower the talking under them;
- add images and other videos on top;
- hide words that are already on screen, and add its own captions from corrected words;
- check the result, all in one call: the words as they will be heard, pictures at the joins, loudness, and warnings (jump cuts in the same framing, choppy pieces, sounds that bury words or cannot be heard, labels too short to read, something covering the face). This is the tough viewer's job, built in.

Sounds: the app comes with a small library of sounds that are free to use, searchable by what they are for, and Claude picks from it. It starts from `highlight/sounds` and its `CREDITS.md`. People can add their own. Generating new sounds is not part of this version.

## 6. Editing rules

### A person can do everything by hand
- By hand: import, trim, split, move, delete, ripple delete, copy, paste, duplicate, undo, redo, zoom the timeline, change volume, edit captions, export.
- The same piece of footage can be used more than once. This replaces the earlier rule "each moment appears at most once", so bringing back a cut and following the words need a design that allows it.
- **The person can delete anything they see.** Nothing on the screen is untouchable. Every thing drawn on the timeline (clips, captions, text, pictures, effects, music, sounds, raw footage, stretches) can be clicked, shows that it is chosen, and goes away with Delete, as one step that can be undone. A whole row can be emptied from its name. Captions can be edited and removed one by one or all at once. The person's original files are still never touched.
- The row formerly called Text is called Titles.

### Mixed media and lanes
- Video (mp4, mov, mkv, webm), images (png, jpg, webp, gif) and sound (mp3, wav, m4a).
- Bring things in by dragging files in, picking them, or pasting. Pasting an image from the clipboard must work.
- Several lanes: main video; overlay lanes above it for images and extra video (move, resize, fade, choose how long); titles; and sound lanes with volume and fades.
- Claude can place all of these too, and can see what is in the media list.

### One project, one edit
A project holds one edit of the video. There are no tabs of different edit versions. This replaced a design with edit tabs, removed after the founder was on one tab while Claude had changed another and saw nothing. Claude never makes a second edit to try something: it changes the one edit, and the person goes back with undo and the history if they do not like it. The "+" for a new edit and the row of edit tabs are gone. Old projects that hold several edits open on the one changed last; the others go to the bin, never deleted for good. In the founder's test project the one edit is "xQc Vibe Coding v3 story".

### Highlight a stretch and delete it
The founder's words: "If you hold down left click and drag across a section of our edited video, it should work as a highlight. Everything highlighted will take some type of effect. If I highlight everything and press backspace, it should delete that whole chunk across all of the layers."

- Hold the left mouse button on empty space of any lane and drag: that time is highlighted across all lanes (footage, titles, captions, overlays, effects, music, sound effects), with its start, end and length written on the ruler.
- A click that does not move only puts the playhead there, as before. Clicking a thing still picks it. Dragging a clip or its edge still moves or trims it.
- Alt+drag starts a highlight even over a clip or title. Shift+drag on the ruler highlights; a plain drag on the ruler still moves the playhead. Escape or choosing anything else clears it.
- Backspace or Delete removes that chunk from every lane and closes the gap (everything after moves earlier by its length). Footage is cut at the two edges. Things only partly inside are shortened at the edge, and things wholly inside go. Animation keys inside go and later ones move earlier. One undo step brings all of it back exactly. Nothing is deleted for good and files are never touched.
- The highlighted stretch is kept in the editor's state (`Selection::stretch`, read with `Selection::highlight`) so later actions, such as "apply an effect to the highlighted part" or a Claude tool, can use it. Those other actions are not built yet.

### Cuts that feel natural
The founder dislikes edits that are choppy because every silence was removed, with the picture visibly stuttering where it would have been smoother to let the speaker finish the sentence.
- Never cut inside a sentence just because there is a pause. Cut between finished sentences or thoughts. Pauses before a punchline stay.
- When a long pause is shortened, leave a natural breath, about 0.3 to 0.5 seconds. Never close it to nothing.
- No run of rapid cuts by accident. If cutting a pause would leave a piece shorter than about 2 seconds, keep the pause.
- Where two pieces of the same shot meet, hide the jump: change the zoom a little, put something over it, let the sound lead the picture, or leave it uncut.
- Removing pauses is a choice with a strength setting, gentle by default, for Claude and by hand. Claude's commands must say this, and must warn when an edit will feel choppy.
- Playing across a cut must not freeze or drop a frame, in the preview and in the export.
- Effects must earn their place. A random shake, pulse or bounce is worse than nothing. Ship a few that look good with easing, not many that look cheap.
- Claude cannot tell how a line was delivered, so it should say so, offer a few choices where it is unsure, and make swapping one quick.

### Edits that are fun to watch
- Zooms with easing, aimed at a point, for drama and comedy: slow push-ins, snap zooms, holds.
- Sound effects on their own lane, placed to the exact moment, with the talking turned down or up around them.
- Animated text and images: pop, slide, shake, fade. Freeze frames, speed changes, and simple flash or shake effects.
- All of it possible by hand and by Claude.
- `FIELD_NOTES.md` holds what went wrong when Claude made a full highlight video with the demo. Treat it as requirements.

### Words are made when asked for, not on import
- Importing a video must be quick: it shows up and plays straight away.
- Getting the words (speech to text) does not start by itself on import. It runs when asked for: when the person asks, or when Claude starts on a stretch and needs the words of that stretch. Only the part that is needed is done, not the whole recording. Claude asking for the whole recording's words to work out a story is a request and is allowed; it just never starts by itself.
- While it runs, the app says plainly that it is getting the words, for which part, and how long is left. A progress bar never sits still for minutes.
- Strictly on request: no working ahead in the background and no setting for it.

### Known problems in the demo, to solve properly
- Whisper hides silences inside words, so word times need checking against the sound.
- Claude chooses by reading only. It cannot tell how a line was delivered.
- Clips can open on leftover on-screen captions from the line before.

### Export
- Exports must not be bigger than the footage (720p was once blown up to 1080p).
- A stopped export must say it was cancelled, not that it failed.
- Claude can start an export and must be able to stop one. Claude never exports unless the person asks.
- A new finished video never overwrites an older one.

## 7. Creative features

After watching Claude's first cut of an 8.5 hour stream, the founder said it was a pile of highlights with no story, and that the editor must let an agent be creative. Claude, through the two tools, must be able to make everything below, and a person must be able to make and change it by hand. These are used across a video to fill the dull stretches and tell the joke, not once.

**Story first.** A long recording becomes a video with a story: what they set out to do, how it went, where it ended. Not the best moments in a row. Claude works the story out from the whole recording before cutting.

- **Crop and split screen.** Any video can be cropped, and the picture laid out in parts: for example the streamer on the left and something else on the right.
- **Little animated characters.** Simple, blocky, deliberately rough characters are wanted: a character that shakes because it is stressed, sweats, waddles across the screen. The founder: "I don't think there's a floor for it." The agent must be able to make such a character itself, without a picture file from the person.
- **Chat reactions popping up** over the video ("lol", and so on), looking like a chat. They show the real Twitch chat, with the real names and lines from that moment of the stream, not made-up lines.
- **Animation is its own thing, with a tab.** Things change over time: a split screen's dividing line pushing over on each yell, a panel growing until it fills the screen, a character being pushed out. The editor has an **Animations** tab where a person can add and change these by hand, and they apply to what is on the timeline (a split screen, a clip's crop, a character, a picture, a text). Claude makes the same animations through the tools; what Claude made, the person can open in that tab and adjust. Claude can tell where someone is yelling from the words themselves (and the app's loudness, where it has it), which is enough to time a push.
- **Length.** There is no fixed length: no minimum and no 25-minute cap, since some videos should run an hour. The only limits are that the video is shorter than the recording and never over 2 hours. The length follows the story and what the person asks for. (This overrides the recommendation in `CREATIVE.md`.)
- **Creative fill about every 30 seconds**, not once a minute. (This overrides `CREATIVE.md`.)
- **Built-in characters and props are fine as defaults, and nothing the person brings is blocked.** If they import a game character, their own art, or an AI company's logo, the editor and Claude use it like any other picture and animate it the same way. No checks, no refusals, no warnings. The only limit is that we do not ship other companies' logos inside the app ourselves.

## 8. Playback and performance

### Playback never pauses to save memory
Playing must be smooth: no stop in the picture or the sound, on raw footage or on the edit, however long the recording. A pause every 2 minutes ruins the experience. Where it is a choice between a worse experience and more disk space, use the disk. Memory savings are wanted, but never paid for with stutter, waiting or pauses the person can notice.

### Speed goals
Measured on the reference machine (RTX 3060, 20 threads):
- Open a 2.5 hour project again: under 2 seconds.
- Click anywhere on the timeline: picture within 150 ms.
- Dragging, trimming and zooming the timeline: smooth at 60 frames a second with 1,000 clips.
- Playing across cuts: no visible freeze.
- First look at a new 2.5 hour video: playing and cutting work within 5 seconds, while words, sound waves and pictures fill in behind.
- Memory under 1.5 GB for that project.

### Rules for development and tests
- Run tests without a window where possible. If a window must open, give it the title "TEST, not the app", keep it small, and close it when done. Windows that must be visible open on a secondary display and never take focus. Nobody takes over the mouse or keyboard without the project owner's approval.
- Agent programs are capped to 8 of 20 threads, so do not change priority or affinity. Run one heavy job at a time, build with at most 4 jobs, test exports on clips under 30 seconds, and measure the speed goals only once, stating that they were taken under the cap.
- No agent or test may play sound out loud, at any hour. Mute first, and check audio by measuring the file.
- Standing team: a lean team that stays, not a new crew for every job. There are ten roles: lead, core, player, timeline, left panels, right panels, bridge, integrator, tester by hand, tester with Claude. New jobs go to them. A role is added only when none of them can do the job, and removed when it is not needed again. An agent forgets everything when its job ends, so each role keeps notes in `company/team/<name>.md` (what it built, where it is, what went wrong and what to watch for, under 400 words, kept up to date). A role reads its notes first and updates them last.

## 9. Who it is for, and hardware

- Customers are streamers and people who record and edit videos. Assume they have a strong computer with an Nvidia RTX card, because streaming and rendering already need one. Weak laptops are not a concern and nothing is held back for them. The app must still say so plainly, and not just fail, on a computer that cannot run it.

## 10. Open questions

- The price, and how people try the product before paying.
- The bridge still counts credits (replaced by the access decision in section 4) and has not been changed yet.
- The "slice by slice" proposals listed in section 5 (named pieces, remembered progress across chats, built-in story know-how) are proposed, not built.
- Applying effects to a highlighted stretch, and a Claude tool for it, are not built yet.

## Change log

| Date | Decision |
|---|---|
| 16 Dec 2026 | Base decisions after testing on a 2 hour 31 minute stream: skip accounts and cloud for now; long videos; everything by hand; mixed media; Claude through MCP; known demo problems; speed goals; look; fun edits; two tools (`search`, `execute`). |
| 17 Dec 2026 | Money: first credits, then replaced the same day by selling access; the editor is meant to be open source. |
| 17 Dec 2026 | Cuts that feel natural. |
| 17 Dec 2026 | The look in `design/mock` is approved. |
| 17 Dec 2026 | Acceptance test: a fresh Claude with only `search` and `execute` remakes `highlight/best-of.mp4`. |
| 17 Dec 2026 | Who uses it: one person, one Claude chat; web Claude reaches the computer through a bridge server; 240-second call limit. |
| 17 Dec 2026 | MCP first; windowless operation from the tray. |
| 17 Dec 2026 | If a link leaks: Allow prompt, no file paths, Stop button. |
| 17 Dec 2026 | Nothing from Claude's side can destroy anything: originals read-only, bin kept 30 days, undo survives closing, no overwriting, limits. |
| 17 Dec 2026 | One public address with OAuth sign-in; no personal links. |
| 17 Dec 2026 | No work done twice: the `helper` code is taken over as is; one engineer owns both ends. |
| 17 Dec 2026 | Sell access, not credits. |
| 17 Dec 2026 | Never play sound in tests. |
| 17 Dec 2026 | Slice by slice with the person as reviewer; the bridge's server part on Vercel. |
| 17 Dec 2026 | One timeline: reel on the left, raw footage on the right. |
| 17 Dec 2026 | One standing team of ten roles. |
| 17 Dec 2026 | Test windows on a secondary display, never disturbing the main one. |
| 17 Dec 2026 | The person can delete anything they see. |
| 17 Dec 2026 | Target customers have RTX cards. |
| 17 Dec 2026 | Words are made on request, not on import. |
| 17 Dec 2026 | Creative features (crop, split screen, characters, chat pop-ups); story first; answers on length, real chat, no blocking of imported art, fill every 30 seconds. |
| 17 Dec 2026 | Playback never pauses to save memory. |
| 17 Dec 2026 | One project, one edit; no tabs. |
| 17 Dec 2026 | Animations tab; the Text row is called Titles. |
| 18 Dec 2026 | Highlight a stretch across all lanes and delete it with one undo. |
