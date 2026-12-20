# Product decisions

This document holds the product rules, by topic. It takes precedence over every other document. Team rules for building and testing are in [DEVELOPMENT_RULES.md](DEVELOPMENT_RULES.md).

## Product
- The product is a desktop video editor that a person's own Claude operates through MCP. Whatever Claude can do, the person can do by hand, for free.
- The app has no Claude chat, no Claude key of ours and no place to paste a key. People use their own Claude on any plan, including Free.
- 2.5 hours of footage feels as quick as 2 minutes. There is no length limit.
- Customers are streamers and video makers with an Nvidia RTX-class PC. On a computer that cannot run the app, it says so plainly.
- The look follows `design/mock`. If a video already has words on screen, the editor leaves its own captions off.
- The project is open source under the GNU General Public License. Claude's side is its own crate that the editor does not depend on.
- Accounts, website, payments, installers and updates are out of scope for now.

## Privacy and safety
- Every new Claude connection must be approved in the app with a click ("A new Claude wants to use your editor. Allow?"). Nothing runs before that. Connections can be seen and removed.
- Claude can only run the editor's own commands on media the person added. It cannot open other files, run programs, read the clipboard or see the screen. No command may take a file path.
- The app shows when Claude is working and has a Stop button.
- The person's original files are only ever read. No part of the app changes, moves or deletes them, whoever asks.
- Claude has no command that permanently deletes. Removing a clip, an edit or a finished video moves it to the project's bin, kept 30 days. Only the person can empty it.
- Every change from Claude is an undo step that survives closing the app. One click puts everything back to before that Claude connected.
- A new finished video never overwrites an older one.
- A cap on videos per hour (the person can raise it) and a stop when the disk runs low limit what a connection can do.
- Videos and speech to text (Whisper) stay on the computer. Only commands, words and small pictures pass through the connection.

## How Claude connects
- Claude has two tools. `search` finds what the editor can do. `execute` runs a small script against the open project, many steps in one call.
- A script runs in a sandbox: no files, no internet, no other programs, with time and memory limits. One script is one undo step, and a script that fails halfway changes nothing.
- Scripts name media by id. The window, scripts and command line share one list of commands.
- Finding and cutting 5 clips from a 2.5 hour stream stays within about 40,000 tokens on top of start-up.
- Claude works live on the open project, also with the window closed (from the tray), and can tell whether it is open. With no project open, Claude can start one.
- Claude on the web reaches the computer through a small server of ours. The app keeps an outgoing connection to it, so nothing on the computer is open to the internet. Each web call answers within 240 seconds, and slow work runs in the background. Media is added in the app, not in the chat.
- Everybody adds the same public address to their AI and signs in with OAuth. No secret appears in any address or chat. The bridge server runs on Vercel for now, and nothing goes online without the founder's approval.
- People pay for access to the Claude connection. There are no credits and nothing is charged per video. Price and free trial are not decided.

## What Claude may and may not do
- Claude exports only when the person asks, and can stop an export it started.
- One person with one Claude chat does everything, including picking the story. The person reviews. Claude says when it cannot tell how a line was delivered.
- Claude works through a recording one stretch at a time. The edited reel sits on the left of the timeline and the raw footage on the right.
- Words are made only on request, only for the part needed, and never in the background. The app says how long is left.
- Acceptance test: a fresh Claude with only `search` and `execute` remakes a video like `highlight/best-of.mp4` from the same stream. Whatever it cannot do is a bug. `execute` covers the whole job and includes a check of the result: words as heard, pictures at the joins, loudness, warnings.
- A small library of free sounds ships with the app, and people can add their own. Generating sounds is out of scope.

## Editing rules
- One project holds one edit, and Claude changes that edit instead of making a second to try something. There are no edit tabs.
- The same footage can be used more than once.
- The person can delete anything they see as one undoable step: any timeline item, a whole row, captions one by one or all at once.
- Dragging on empty lane space highlights a stretch across all lanes. Backspace or Delete removes it from every lane and closes the gap in one undo step.
- A pause never causes a cut inside a sentence. Pauses before a punchline stay.
- A shortened pause keeps a breath of about 0.3 to 0.5 seconds. A cut that would leave a piece under about 2 seconds is not made.
- A jump between pieces of the same shot is hidden or left uncut. Pause removal has a strength setting, gentle by default, and Claude warns when an edit will feel choppy.
- Playing across a cut never freezes or drops a frame, in preview and export.
- Effects are few and eased.
- Supported media: video (mp4, mov, mkv, webm), images (png, jpg, webp, gif), sound (mp3, wav, m4a), added by dragging, picking or pasting.
- Exports are never bigger than the footage. A stopped export says it was cancelled.

## Creative features
- Claude and the person can both make crop and split screen, simple blocky animated characters (Claude makes them without a picture file), eased zooms, sound effects and animated text and images, about every 30 seconds across a video.
- A long recording becomes a video with a story: what they set out to do, how it went, where it ended.
- A video has no minimum length and no 25-minute cap. It is shorter than the recording and at most 2 hours.
- Chat pop-ups show the real chat, with real names and lines from that moment.
- An Animations tab lets a person add and change animations, including ones Claude made.
- Anything the person imports is used like any other picture, with no checks, refusals or warnings.

## Playback and performance
- Playback never pauses to save memory, in picture or sound, however long the recording.
- A 2.5 hour project opens in under 2 seconds, and a timeline click shows its picture within 150 ms.
- Dragging, trimming and zooming run at 60 frames a second with 1,000 clips.
- A new 2.5 hour video plays and cuts within 5 seconds while words, waves and pictures fill in. Memory stays under 1.5 GB.

History: `git log`. This file replaced `FOUNDER_CHANGES.md` (decisions of 16 to 18 December 2026).
