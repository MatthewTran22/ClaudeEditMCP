# Founder's changes, 16 December 2026

This file beats SPEC.md wherever they disagree. The founder tested a rough version on a 2 hour 31 minute stream, liked the clips, and changed the direction.

## Skip for now
- Accounts, sign-in, the cloud server, the website, Stripe, prices, usage limits, installers, code signing, updates. The app opens straight to the editor and works fully offline.
- Do not leave half-built hooks for these. Keep the core separate from the window so they can be added later.

## Must have: long videos
- Built for long footage from the start: 2.5 hours must feel as quick as 2 minutes. No length limit.
- Speech to text runs on this computer with Whisper, as in the demo. Nothing is sent anywhere by the app itself.

## Must have: a person can do everything by hand
- This is a real editor first. Claude is a fast pair of hands, not the only way in.
- By hand: import, trim, split, move, delete, ripple delete, copy, paste, duplicate, undo, redo, zoom the timeline, change volume, edit captions, export.
- The same piece of footage can be used more than once. This replaces the "each moment appears at most once" rule, so bringing back a cut and following the words need a design that allows it.

## Must have: mixed media
- Video (mp4, mov, mkv, webm), images (png, jpg, webp, and gif), and sound (mp3, wav, m4a).
- Bring things in by dragging files in, picking them, or pasting. Pasting an image from the clipboard must work.
- Several lanes: main video, overlay lanes above it for images and extra video (move, resize, fade, choose how long), text, and sound lanes with volume and fades.
- Claude can place all of these too, and can see what is in the media list.

## Must have: Claude through MCP
- Claude works on the same project the person has open, live, and every Claude change is one undo step.
- Learn from the demo's tools in editor/src: reading words in compact chunks, cutting by first and last words, searching, small picture sheets only when needed, slow work in the background, several finished clips from one long video.
- Keep it cheap. Finding and cutting 5 clips from a 2.5 hour stream cost about 40,000 tokens on top of start-up. Do not go above that.

## Known problems in the demo, to solve properly
- Whisper hides silences inside words, so word times need checking against the sound.
- Claude chooses by reading only. It cannot tell how a line was delivered.
- Clips can open on leftover on-screen captions from the line before.

## Speed goals, on this computer (RTX 3060, 20 threads)
- Open a 2.5 hour project again: under 2 seconds.
- Click anywhere on the timeline: picture within 150 ms.
- Dragging, trimming and zooming the timeline: smooth at 60 frames a second with 1,000 clips.
- Playing across cuts: no visible freeze.
- First look at a new 2.5 hour video: playing and cutting work within 5 seconds, while words, sound waves and pictures fill in behind.
- Memory under 1.5 GB for that project.

## Look
- The founder called the first demo's look "slopped" and wants it pleasing to the eye with the feel of a normal video editor, in the family of CapCut but not a copy of it.

## Must have: edits that are fun to watch
- Zooms with easing, aimed at a point, for drama and comedy: slow push-ins, snap zooms, holds.
- Sound effects on their own lane, placed to the exact moment, with the talking turned down or up around them.
- Animated text and images: pop, slide, shake, fade. Freeze frames, speed changes, and simple flash or shake effects.
- All of it possible by hand and by Claude.
- FIELD_NOTES.md, if it exists, holds what went wrong when Claude made a full highlight video with the demo. Treat it as requirements.

## Must have: Claude's side is two tools, not many
The founder's decision, after Cloudflare's "Code Mode". It replaces the tool list in SPEC.md section 7.
- `search`: find what the editor can do, with short examples. `execute`: run a small script against the open project that can do many steps in one go: search words, choose, cut, place media, zoom, add sounds, check, export.
- Why: cheaper for creators, and a reason to choose this editor. Measured on the 5 clip job in the demo: tool descriptions about 1,300 tokens, reading the stream about 25,000, and 12 rounds that each go over everything again. So the saving must come mostly from fewer rounds and from filtering inside the script, not from shorter descriptions.
- The most common commands belong in the description of `execute`, so a simple job needs no search first.
- Results are short by default. A script returns only what it asks for. Pictures only when asked.
- A script runs in a sandbox inside the app: no files, no internet, no other programs, with time and memory limits. One script is one undo step, and if it fails halfway nothing is changed.
- The app reads and writes the person's files. Claude chat itself cannot open them, so the script names media by its id in the project.
- The same commands also work from a command line, for Claude Code and for testing.
- Keep every command in one list that the window, the script and the command line all share.
- company/TOOLS_TEST.md, if it exists, holds measured results of this approach against separate tools. Use them.

## How it makes money (decided 17 December)
- People use their own Claude, any plan including Free, through our MCP connection. There is no Claude chat inside the app, no Claude key of ours, and no place to paste a key.
- Using Claude with the editor costs credits that people buy from us, the way Higgsfield sells credits, but for editing. Editing by hand is free.
- The editor is meant to be open source. The connection to Claude and the credits are a separate, private part.
- Later, not in this build: a small cloud server holds accounts and credits and is what Claude connects to. The app connects out to it, so nothing on a customer's computer is open to the internet. Only commands, words and small pictures pass through; the video stays on the computer.

What that means for this build:
- No accounts, credits or server yet. Claude reaches the app through a local MCP address, for testing.
- Put everything for Claude (search, execute, the local MCP address) in its own crate that the open source editor does not depend on and builds without.
- Every script from Claude goes through one door in that crate, where a credit check can be added later. Have it write down, for each script, what was done and how many seconds of video were read, changed and exported, so we can decide what a credit should buy.
- A script that fails must be easy to recognise there, because failed work will never cost credits.
- Cheap in tokens matters even more now: someone on Claude's Free plan has little to spend.

## Must have: cuts that feel natural (17 December, from the founder watching)
He hates edits that are choppy because every silence was removed, with the picture visibly stuttering where it would have been smoother to let her finish the sentence.
- Never cut inside a sentence just because there is a pause. Cut between finished sentences or thoughts. Pauses before a punchline stay.
- When a long pause is shortened, leave a natural breath, about 0.3 to 0.5 seconds. Never close it to nothing.
- No run of rapid cuts by accident. If cutting a pause would leave a piece shorter than about 2 seconds, keep the pause.
- Where two pieces of the same shot meet, hide the jump: change the zoom a little, put something over it, let the sound lead the picture, or leave it uncut.
- Removing pauses is a choice with a strength setting, gentle by default, for Claude and by hand. Claude's commands must say this, and must warn when an edit will feel choppy.
- Playing across a cut must not freeze or drop a frame, in the preview and in the export.
- Effects must earn their place. A random shake, pulse or bounce is worse than nothing. Ship a few that look good with easing, not many that look cheap.
- Claude cannot tell how a line was delivered, so it should say so, offer a few choices where it is unsure, and make swapping one quick.

## While building
- The founder sees any window you open and takes it for the product. Run tests without a window where you can. If one must open, give it the title "TEST, not the app", keep it small, and close it when done.
- The founder is using this computer. Heavy work made it roar. All agent programs are capped to 8 of 20 threads, so do not change priority or affinity. Run one heavy job at a time, build with at most 4 jobs, test exports on clips under 30 seconds, and measure the speed goals only once, saying they were taken under the cap.

## The look is approved (17 December)
The founder saw the mock in design/mock and is happy with it. Build the front end to match it closely. Do not redesign it. One fix: when a video already has words on screen, the editor notices and leaves its own captions off.

## The test this app must pass (17 December)
The founder's point: the highlight video in highlight/best-of.mp4 was made with custom code and ffmpeg, so it did not test the product. The real test:

**A fresh Claude with only `search` and `execute`, no shell, no code of its own outside execute, no ffmpeg, remakes a video like highlight/best-of.mp4 from the same stream.** The plan is in highlight/make.py, which shows every cut, zoom, sound and label it needed. The AI tester runs this test, and whatever it cannot do is a bug.

So `execute` must be able to:
- build one video out of many moments, in any order, and trim, move and remove each one by its id
- zoom to the face, a point or a box, at a word or a time, with easing
- freeze, speed up, slow down, fade, go black or black and white, and join moments with a simple transition
- add, move and remove text and labels, with a style and a way in and out
- add sounds and music at a word or a time, set their volume, and lower the talking under them
- add images and other videos on top
- hide words that are already on screen, and add its own captions from corrected words
- check the result, all in one call: the words as they will be heard, pictures at the joins, loudness, and warnings (jump cuts in the same framing, choppy pieces, sounds that bury words or cannot be heard, labels too short to read, something covering the face). This is the tough viewer's job, built in.

Sounds: the app comes with a small library of sounds that are free to use, searchable by what they are for, and Claude picks from it. Start from highlight/sounds and its CREDITS.md. People can add their own. Generating new sounds is not part of this version.

## Who uses it, and how (17 December)
- One person with one Claude chat does everything. No crews. The main test prompt is a casual one: "I have these videos, images and sounds in my project, make me a highlight video". The same Claude picks the story and does the edit.
- Judging, polishing and choosing extra sounds is up to the person. Keep the check command, but small: what will be heard, pictures at the joins, and the few warnings that matter. Build it last.
- Most people will use Claude on the web, not the desktop app. Claude on the web cannot reach a computer, so a small server of ours sits between them: Claude calls the server, and the app keeps an outgoing connection open to it. That server is built separately. In this build, keep the Claude crate's way of receiving a script separate from running it, so the same code can take scripts from the local address now and from that outgoing connection later.
- Assets are added in the app, not in the chat: files attached to a Claude chat do not reach us. Claude sees them in the media list by name, kind, length and a small picture.
- Each call from the web must answer within 240 seconds, so slow work runs in the background and a script can wait for it in a later call.

## MCP first (decided 17 December)
What people buy is videos edited through their own Claude. The app is the free helper that does the work on their computer, and the place to look and fix things by hand.
- Everything in the app that Claude needs comes before polish: project, media, `search` and `execute`, export, correct word times. If time runs short, cut hand editing extras first, never Claude's side.
- The app must do Claude's work with its window closed, from the tray, and open the window when the person asks. Claude can tell whether the window is open.
- If no project is open, Claude can start one and is told plainly when there are no files in it yet.
- The bridge between Claude and the app is being built separately in the folder `bridge`. Its PROTOCOL.md, once it exists, is how the app will connect. Do not build that connection yet, only leave the clean place for it.
- Later: a small preview of the finished video inside the Claude chat. So export must be able to make a small, short preview file quickly.

## If a link leaks (17 December)
- A link alone is never enough. The first time a new Claude connection uses a link, the app asks the person: "A new Claude wants to use your editor. Allow?" Nothing runs until they say yes on the computer. They can see what is connected, remove it, and get a new link in one click.
- Whatever happens, Claude's side can only run the editor's own commands on media the person added. It can never open other files, run programs, read the clipboard or see the screen. No command may take a file path.
- The app shows when Claude is working, and has a Stop button.
- Launch needs real sign-in, with one address for everybody and no secret in it.

## Nothing from Claude's side can destroy anything (17 December)
Assume a stranger is sending the commands.
- The person's original files are only ever read. No part of the app changes, moves or deletes them, whoever asks.
- Claude has no command that permanently deletes. Removing a clip, an edit or a finished video moves it to the project's own bin, kept 30 days, and only the person can empty it, in the app. The demo's delete command removes finished clips for good: do not copy that.
- Every change from Claude is an undo step that survives closing the app, and "put everything back to before this Claude connected" is one click.
- A new finished video never overwrites an older one.
- Limits, so nobody can burn through credits or fill the disk: a cap on videos per hour that the person can raise, and a stop when the disk runs low.

## One public address, no personal links (17 December)
The founder rejected personal MCP links: anything secret in an address gets leaked. This replaces them.
- Everybody adds the same public address to their AI. Adding it opens our sign-in page (OAuth, as Claude's connectors support). The AI's own servers keep the resulting key. The person never sees it, and it never appears in a chat.
- The app signs in to the same account. The bridge matches the two by account.
- The first use from a new connection still needs "Allow" in the app. Connections can be seen and removed there and on the website.
- The personal links in the first bridge are only for testing on this computer. They must not go online. Sign-in is the next thing to build after the bridge works.

## No work done twice (17 December)
- The bridge's server part is its own program. Its `helper` folder is the app's side of the connection, already written and tested. The app takes that code over as it is. Nobody writes a second version.
- The Claude engineer owns both ends from now on: Claude's tools in the app, and the connection taken from `helper`. Once the app has it, `helper` is kept only for testing the server.
- After the bridge has been attacked and fixed, there is no separate bridge crew. What is left, sign-in and credits, goes to the developer team.

## Sell access, not credits (17 Dec 2026)

The founder decided: people pay for access to the Claude connection. There are no credits and nothing is counted or charged per video. This replaces every earlier mention of credits, here and in SPEC.md.

- Why it fits: the person's own Claude does the thinking and their own computer does the work, so one more video costs us almost nothing.
- The bridge only has to answer one question: does this account have access right now?
- Not decided yet: the price, and how people try it before paying.
- The bridge code still counts credits. It has not been changed yet.

## Never play sound (17 Dec 2026)

No agent or test may play sound out loud on the founder's computer, at any hour. Mute first, and check audio by measuring the file.

## Slice by slice, with the user as reviewer (17 Dec 2026)

From the founder:
- People will mostly work through a video slice by slice, not in one go. The user watches and asks for changes.
- There are only two roles, story editor and video editor, and one Claude does both. The user is the reviewer.
- The customer's Claude limit is between them and Claude. It is not our cost, and it is not a reason to hold back quality or features.

Proposed to the founder, not built yet:
- Claude lists moments, the user picks, each moment is edited and watched as its own named piece, then they are joined and exported.
- Approved pieces stay put. The app remembers progress across chats. "This one" means the piece being watched.
- The story and editing know-how lives inside our tool, so a one-line request is enough.

## The bridge runs on Vercel, serverless (17 Dec 2026)

The founder wants the MCP server on Vercel for now, as a serverless architecture. The plan is VERCEL.md. Nothing goes online without the founder's yes.

## One timeline: the reel on the left, raw footage on the right (17 Dec 2026)

The founder corrected our picture of "slice by slice". It is not a list of moments to pick from. It means:
- The recording lies on the timeline of the desktop app. Claude works through it from the start, one stretch at a time, for example minute 0 to 30.
- What it has done is one highlight reel on the left, snipped together and playable as one video.
- To the right of it, on the same timeline, is the rest of the raw footage that was not edited yet.
- The person sees this in the real editor, watches the reel so far, asks for changes, and Claude goes on with the next stretch.
This replaces the list of moments in SLICES.md as the main way of working, and needs the timeline screen that was on hold.

## One standing team (17 Dec 2026)

The founder wants a lean team that stays, not a new crew for every job. There are ten people: lead, core, player, timeline, left panels, right panels, bridge, integrator, tester by hand, tester with Claude. New jobs go to them. Add a role only when none of them can do it, and take it off the office when it is not needed again.

An agent forgets everything when its job ends. So each person keeps notes in `company/team/<name>.md`: what they built, where it is, what went wrong and what to watch for, under 400 words and kept up to date. They read their notes first and update them last.

## Do not disturb the main monitor (17 Dec 2026)

The founder works on the main monitor, in VS Code. Tests run in a hidden browser. Any window that must be visible opens on the other monitor, the left one that is not primary (x from -2560 to 0), and never takes the focus. Go by position: Windows calls the primary one DISPLAY2. Nobody takes over the mouse or keyboard without the founder's yes.

## The person can delete anything they see (17 December)

Nothing on the screen is untouchable. Every thing drawn on the timeline (clips, captions, text, pictures, effects, music, sounds, raw footage, stretches) can be clicked, shows that it is chosen, and goes away with Delete, as one step that can be undone. A whole row can be emptied from its name. Captions can be edited and removed one by one or all at once. The person's original files are still never touched.

## Who it is for: people with a real graphics card (17 December)

Customers are streamers and people who record and edit videos. Assume they have a strong computer with an Nvidia RTX card, because streaming and rendering already need one. Weak laptops are not a worry and nothing is held back for them. The app must still say so plainly, and not just fail, on a computer that cannot run it.

## Words are made when asked for, not on import (17 December)

Importing a video must be quick: it shows up and plays straight away. Getting the words (speech to text) does NOT start by itself on import. It runs when it is asked for: when the person asks, or when Claude starts on a stretch and needs the words of that stretch. Only the part that is needed is done, not the whole recording. While it runs, the app says plainly that it is getting the words, for which part, and how long is left. A progress bar never sits still for minutes.

Decided the same day: strictly on request. No working ahead in the background and no setting for it.

## Creativity is rewarded: split screens, little animations, chat pop-ups (17 December)

After watching Claude's first cut of an 8.5 hour stream, the founder said it was a pile of highlights with no story, and that the editor must let an agent be creative. Claude, through the two tools, must be able to make these, and a person must be able to make and change them by hand:

- **Crop and split screen.** Any video can be cropped, and the picture laid out in parts: for example the streamer on the left and something else on the right.
- **Little animated characters.** Simple, janky, blocky is fine and wanted: a character that shakes because it is stressed, sweats, waddles across the screen. "I don't think there's a floor for it." The agent must be able to make such a character itself, without a picture file from the person.
- **Chat reactions popping up** over the video ("lol", and so on), looking like a chat.
- These are used across a video to fill the dull stretches and tell the joke, not once.

**Story first.** A long recording becomes a video with a story: what they set out to do, how it went, where it ended. Not the best moments in a row. Claude works the story out from the whole recording before cutting.

Also found the same day: Claude can start an export but cannot stop one; exports must not be bigger than the footage (720p was blown up to 1080p); a stopped export must say it was cancelled, not that it failed. Claude never exports unless the person asks.

## Answers to the lead's five questions (17 December)

These beat the recommendations in CREATIVE.md.

1. **Whole recording's words for a story: yes.** Claude asking is a request. It just never starts by itself on import.
2. **No fixed length.** No minimum, and no 25-minute cap: some videos should run an hour. The only limits: shorter than the recording, and never over 2 hours. The length follows the story and what the person asks for.
3. **Chat pop-ups show the real Twitch chat**, with the real names and lines from that moment of the stream. Not made-up lines.
4. **Built-in characters and props are fine as defaults, and nothing the person brings is blocked.** If they import Super Mario, their own art, or the ChatGPT, Claude or Gemini logo, the editor and Claude use it like any other picture and animate it the same way. No checks, no refusals, no warnings. (We just do not ship other companies' logos inside the app ourselves.)
5. **Creative fill about every 30 seconds**, not once a minute.

## Playback never pauses to save memory (17 December)

Playing must be smooth: no stop in the picture or the sound, on raw footage or on the edit, however long the recording. A pause every 2 minutes "ruins the experience". Where it is a choice between a worse experience and more disk space, use the disk. Memory savings are wanted, but never paid for with stutter, waiting or pauses the person can notice.

## One project, one edit: no tabs (17 December)

A project holds ONE edit of the video. There are no tabs of different edit versions. The founder opened the app, was on one tab while Claude had changed another, saw nothing, and called the tabs "really dumb". Claude never makes a second edit to try something: it changes the one edit, and the person goes back with undo and the history if they do not like it. The "+" for a new edit and the row of edit tabs go away. Old projects that hold several edits open on the one changed last; the others go to the bin, never deleted for good.

## Animation is its own thing, with a tab (17 December)

Things change over time, and that is animation: a split screen's dividing line pushing over on each yell, a panel growing until it fills the screen, a character being pushed out. The editor has an **Animations** tab where a person can add and change these by hand, and they apply to what is on the timeline (a split screen, a clip's crop, a character, a picture, a text). Claude makes the same animations through the tools; what Claude made, the person can open in that tab and adjust. Claude can tell where someone is yelling from the words themselves (and the app's loudness, where it has it): that is enough to time a push.

Also decided: the Text row is called Titles. In the founder's test project the one edit is "xQc Vibe Coding v3 story".

## Highlight a stretch and delete it (18 December)
The founder's words: "If you hold down left click and drag across a section of our edited video, it should work as a highlight. Everything highlighted will take some type of effect. If I highlight everything and press backspace, it should delete that whole chunk across all of the layers."

The rule:
- Hold the left mouse button on empty space of any lane and drag: that time is highlighted across ALL lanes (footage, titles, captions, overlays, effects, music, sound effects), with its start, end and length written on the ruler. A click that does not move only puts the playhead there, as before. Clicking a thing still picks it; dragging a clip or its edge still moves or trims it. Alt+drag starts a highlight even over a clip or title. Shift+drag on the ruler highlights; a plain drag on the ruler still moves the playhead. Escape or choosing anything else clears it.
- Backspace or Delete removes that chunk from every lane and closes the gap (everything after moves earlier by its length). Footage is cut at the two edges; things only partly inside are shortened at the edge, things wholly inside go, animation keys inside go and later ones move earlier. One undo step brings all of it back exactly. Nothing is deleted for good and files are never touched.
- The highlighted stretch is kept in the editor's state (`Selection::stretch`, read with `Selection::highlight`) so later actions, such as "apply an effect to the highlighted part" or a Claude tool, can use it. Those other actions are not built yet.
