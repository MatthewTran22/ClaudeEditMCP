# Timeline engineer: notes

## Layout (`app/ui/timeline/src`)
- `scene.rs`: what is on the lanes as plain data (`Block`, `Target`) and what lies under a point (`Hit`). No drawing, tested natively. `captions_are_a_band` decides the quiet captions band; draw and mouse both ask it, so what is drawn and what is clicked agree.
- `draw.rs`: canvas painting only. `is_chosen` says what gets the outline.
- `mouse.rs`: pointer down/move/up, right-click menus, overview. One drag = `begin_drag`, `preview_drag`, `finish_drag`.
- `remove.rs`: everything about taking things away. `plan(selection, timeline, captions, leave_gap)` turns what is chosen into the commands of ONE edit. Delete key, toolbar button, menus and Details all go through it. Also lane-name click/menu and `fix_words` (caption text).
- `actions.rs` (keys, toolbar), `keys.rs`, `viewport.rs`, `ruler.rs`, `drag.rs` (raw picking).
- Details for caption / whole lane / raw part: `ui/panels/src/right/caption.rs`.

## Rules built in
- Everything drawn is clickable and deletable. Selection fields: `clips`, `items`, `cuts`, `caption`, `raw` (dragged range), `slice`, `whole` (`Whole::Lane(kind)` or `Whole::Raw(index)`).
- Caption: click chooses it and moves the playhead; Delete = `EditCaption::Hide`.
- Band: click chooses the captions row (`Whole::Lane(Captions)`); Delete = captions.on false.
- Lane name: click chooses all on that lane; right-click "Remove all ...". Main by name only shows a hint; its clips go through a real selection (click, Ctrl+A).
- Raw: click chooses the part (and seeks); drag chooses a range; Delete = `Command::RemoveRaw` (new, core, undoable, files untouched).

## Traps
- Sending the same `Hide` twice shows the caption again. `plan` only hides a caption that is on screen right now, found by (clip, first word), never by index.
- `FixWords` is per media file, so the same words change wherever that footage is used. After a fix every new word carries the first old key; a caption is therefore identified by (clip, first key).
- Captions are recomputed on every change; do not keep their index.
- `Selection` is compared and defaulted widely: add fields with `..Selection::default()`.
- Deleting clips leaves cut pieces (Bring back); that is core's design.
- The lane `.n` name span has the click; the Mute/Hide buttons next to it are separate.

## Checked in a real page (release build, headless muted Chrome, own project copy)
Real mouse and key events through the DevTools protocol, one script per kind: click, chosen (Details and redraw), Delete, state gone in the engine, Ctrl+Z, state back. Works for clip, stretch, caption, captions band, text, overlay picture, effect, music, sound effect, raw range, whole raw part, every lane name (click and right-click "Remove all"), Ctrl+A then Delete. Main's name deletes nothing. Caption words edited in Details show in lane and preview; export of 10 s without captions differs from the one with them (150 of 300 frames, our caption gone).
- Traps found there: (1) press Ctrl+Z only if Delete changed something, or it undoes older history; (2) stacked Effects rows were 4 px each, so a lane now grows 12 px per row (`lib.rs` lane style); (3) at 1440x900 the last lane (Sound effects) is under the fold; the lane area scrolls.
- The scripts live outside the repo (scratchpad `editor/timeline-check`).

## Founder round 2 (lanes)
- A click on the captions lane always chooses the ONE caption under it (`Scene::block_under`, 3 px reach so a 1 px caption in a band can be picked); `Hit::CaptionsRow` is gone. The whole row is chosen only from the lane name. A chosen thin caption is drawn as a white bar with black edges (`chosen_mark`).
- Text, Effects and Overlay use one look: filled rounded block (`pill`), name inside only if it fits, otherwise only the hover text (`mouse::hover` sets `title` from `block_under`). No loose text. Rows are packed by time in core `place_items`, never by drawn width (test in `remove.rs`); a lane's height is 14 px per row.
- Empty lanes show a hint (`lane_hint`); the Effects lane is always shown for that. A block whose file is missing on a lane other than Main is dashed with "File missing".
- Zoom slider and +/- are correct (Fit = 0 at the left, + moves right); nothing changed.

## Open
- A chosen cut mark has no Delete.
- "Deleted N clips and M things" notes stay on screen after Undo (kit report list, not changed).
- Claude's tools do not know `RemoveRaw` yet (crates/claude).
- Four media tests and the two-guides test fail only in a worktree (git-ignored sounds and Whisper tools missing, CRLF in the plan text).
