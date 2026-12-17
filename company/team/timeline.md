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

## Open
- Not run in a real page (no wasm build, no headless Chrome pass): only unit tests. The mouse glue (`down`, menus, lane name) is untested.
- A chosen cut mark has no Delete.
- Ctrl+A does not choose captions.
- Claude's tools do not know `RemoveRaw` yet (crates/claude).
