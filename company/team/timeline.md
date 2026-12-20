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
- The scripts live outside the repo (scratch folder `editor/timeline-check`).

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

## crates/draw (slice D2): the drawer for characters and props
One drawer for export (native) and page (wasm), on `tiny-skia` 0.12 only. No files, threads, fonts, clock or randomness. API:
- `draw_figure(&Figure, &Pose, w, h) -> Option<Pixmap>`; `draw_figure_into(&mut Pixmap, ..)` draws over a picture already there (a figure with `picture`: the caller draws the picture first).
- `draw_prop(PropKind, &Pose, w, h)`; `draw_bubble(kind, w, h, body [l,t,w,h], tip, line_width)` is the white shape with its tail (the words are a separate text layer).
- `samples::{all, stressed, props, case_names, render_case}` is the table of test poses; `fingerprint(&Pixmap)` is the golden hash.
Pixels are premultiplied RGBA (`Pixmap::data()`); a canvas wants `demultiply()` first.
Rules of the drawing (core's K2 must match them):
- A figure is fitted into the middle of the box from its own bounds united with the unit square (-1..1), the same for every pose, so poses never change its size. Drops use the same units; they are not turned or flipped with the body (core puts them where they go). Keep drops inside -1..1 or they are cut off.
- `Pose::turn` and stretch are round the middle of those bounds. A part turns round its own middle; a `Line` part round its first end (shoulder/hip), so put the joint first. The face goes with the `Head` part, or with the body if there is none.
- Rectangles and ovals get their outline as a larger dark fill underneath (cheap); polygons and lines are stroked.
Tests: `cargo test -p editor-draw` (golden fingerprints in `tests/golden.txt` for 4 characters x 8 faces x 2 sizes, 12 poses, 10 props; accept new art with `DRAW_BLESS=1` after looking at `examples/sheets`). Native against wasm: `examples/dump`, `examples/wasm_probe` (feature `wasm-probe`, target wasm32) and `node tools/compare.mjs`: all 108 pictures are identical byte for byte, release and debug, without wasm SIMD. Speed: `cargo run --release -p editor-draw --example speed` (about 0.3 ms resting, 0.6 ms shaking with 3 drops at 256 px).
Not done: bubble tail placement rules (K2 decides the tip), `Paint::Bubble`, drawing the person's picture (caller's job), props with moves.
- crates/draw, art fix: every part has a light rim (RIM 0.035) outside its dark outline so characters read on dark footage; arms and legs are at least 0.16 wide with a dark edge. `examples/limbs` shows all four on dark, light and busy pictures at 64 and 256 px. `draw_prop` already uses the pose's turn, squash and flip (test added).

## One project, one edit (screen)
- No edit tabs, no "+", no "All edits" in Export. The project opens on `ui/state/src/edits.rs shown_edit` (the last edit in the list; nothing records which changed last). Others wait under project menu "Older edits (N)..." (`OlderWindow`): "Open this one instead" moves it to the end of the list (`MoveTimeline`, undoable) and shows it; "Move to bin" is `DeleteTimeline`. Nothing is deleted for good.
- `lanes_shown` (timeline lib.rs): every lane but Captions is always shown, so empty ones carry their hint. The Text lane is called "Titles" (lane name, hint "Titles and labels you add", Details "Title", "Remove all titles"). The left tab is still "Text": it also holds the caption style, so renaming it would mislead; proposal: split it into "Titles" and "Captions" tabs.
- Page check: `<scratch>/editor/one-edit` (before.png, after.png, older.png, menu.png). Not seen in the page: the export window (the checked edit was empty).

## Highlight a stretch (founder, 18 December; branch `timeline-range`)
- Core: `Command::DeleteRange {timeline, from, to, why}` (`crates/core/src/apply/range.rs`). Works out where every item is BEFORE touching anything (from the layout), then `cut_stretch` on Main (pieces stay switched off, so Bring back still works), then per item: ends before = stays; starts at or after the end = moves up (only Timeline anchors need a rewrite; Moment anchors follow their clip); wholly inside = removed (`drop_item`, a split frees what was inside it); starts before and ends inside = `End::After(from - start)`; starts inside and ends after = starts at the join (`Anchor::Timeline(from)`), shorter, and its file offset (Sound, video Picture) and path keys move on by what was lost; spans the whole stretch = shorter by the stretch. Moves, faces, bubbles anchored to cut clips go to the join. Animation keys: inside (or tied to a newly cut clip) go, later ones move up, an animation with no keys left goes. Refused: empty or backwards stretch, or one with nothing in it.
- Not done in core: the raw footage after the reel and slices are not changed by it; a slice left without clips just has none. Items by hand (`by_hand`) are NOT protected from it (the range is the person's wish; Claude gets no special path).
- UI (`ui/timeline/src/range.rs`, `mouse.rs`): `Drag::Range`. The rule is written at the top of `range.rs` and in PRODUCT_DECISIONS.md. Press on empty lane space + move over 4 px = highlight (plain click = seek, as before). Clip, edge, item, caption, cut mark, raw, stretch name keep their meaning; Alt+drag over clip/item/caption/cut starts a highlight. Ruler: Shift+drag highlights, plain drag still scrubs. Shift/Ctrl on empty space still add to a choice. The ends snap (only when the Snap button is on) to clip edges, the playhead, 0 and the end, within 8 px. Clamped to the edit's length, so a highlight cannot reach into the raw footage.
- State: `Selection::stretch` (existing, unused until now) holds it; `Selection::highlight()` is the accessor. Any `choose(...)` clears it, so "click elsewhere clears" comes free. `remove::plan` returns one `DeleteRange` when a stretch is highlighted (Shift+Delete does the same: a ripple, there is no gap option). After the edit the playhead goes to the join.
- Drawing: `draw::highlight` paints a translucent band with end lines on every lane (all lanes, the Stretches row and the ruler); the ruler also writes "0:10.0 - 0:20.0 (10.0 s)".
- Open: no auto-scroll while dragging past the edge of the view (zoom out first); the highlight does not follow the playhead or survive an Undo made elsewhere; Claude's tools do not know `DeleteRange` yet (crates/claude).
- Tests: core `tests/range.rs` (9), timeline `range.rs` (5) and `remove.rs` (2 new).
