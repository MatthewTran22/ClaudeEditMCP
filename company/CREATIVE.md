# Creative edits: split screens, little characters, chat pop-ups, story first

Build plan by the lead, 17 December 2026. PRODUCT_DECISIONS.md ("Creativity is rewarded") beats this file. This file beats ARCHITECTURE.md only for the new things it names. Target: working by 23 December.

Standing rules this plan keeps: all Rust; the person's files are only read; nothing Claude does deletes for good (removing goes to the bin or undo); Claude never sees a file path; everything on screen can be clicked and deleted by the person as one undo step; words are made only when asked for; never play sound; tests run without a visible window.

---

## 0. The one decision everything hangs on: how preview and export stay the same

Today the rule is already "one description, two drawers": `editor_core::layers_at` turns a frame into a list of `Layer`s, all maths (easing, fades, shakes) is done there, and drawers only place rectangles. The page places them with CSS (`ui/player/src/pure.rs layer_css`), the export with tiny-skia (`crates/media/src/render.rs`). Words are drawn once, by `editor_playback::text::draw`, and both sides use that picture (the page fetches it as a PNG from `/text`).

We keep that and extend it in three ways:

| New thing | Where its maths is | How the preview draws it | How the export draws it | Same because |
|---|---|---|---|---|
| Crop, split screen, picture in picture | `layers_at` (new: cell boxes, `Layer::window`) | A `<video>`/`<img>` placed by CSS; a cell is a wrapper `<div>` with `overflow:hidden` | tiny-skia `place`, clipped to the window rectangle | Only rectangles: the same numbers placed two ways. Tested by pictures (below) |
| Characters and props | `layers_at` works out a `Pose` (face, part angles, drop positions) for the frame | A `<canvas>` per character, filled by **the same Rust drawing code compiled to wasm** (`crates/draw`) | The same `crates/draw` code, native, into a pixmap, then `place` | One drawer for the shapes. Two drawers only for rectangles, as today |
| Chat lines, speech bubbles | `layers_at` places each line (rising, popping) | PNG from `/text`, as titles today | `text::draw`, as titles today | Already one drawer for words |

**Chosen: one shared Rust drawer (`crates/draw`, tiny-skia, no files, no threads, no fonts) for shapes, used by the export natively and by the page as wasm.** Rejected:
- *Two drawers* (Canvas 2D in the page, tiny-skia in the export): every shape, stroke, join and gradient would have to be matched by hand and would drift. Twice the work, and sameness could only be hoped for.
- *The engine draws every frame of a character and the page fetches PNGs* (as words do): words change rarely, so one picture serves many frames. A shaking, sweating character changes every frame: 60 requests a second per character, and scrubbing would lag. Words keep this path; characters do not.
- *One WebGL canvas for the whole stage*: right in the long run, too big for 6 days, and would rewrite the player that works.

Why wasm is fine here: the page is already Rust in wasm; tiny-skia builds for `wasm32-unknown-unknown`; a character is a few dozen filled shapes at a few hundred pixels, under 1 ms a frame. The page writes the pixels with `putImageData` into the character's `<canvas>`, sized to its shown size times the screen's pixel ratio, so it stays sharp.

### A bug this found before we start
`Layer::crop` means two different things today. The export (`render.rs place`) cuts the part out and stretches it to fill the layer's box. The preview (`pure.rs layer_css`) uses `clip-path: inset(...)`, which hides the edges of an unstretched picture, so the visible part is smaller. A cropped overlay picture already looks different in preview and export. **Rule from now on: the crop is the part of the source that is shown, and that part fills the layer's box.** `layers_at` makes the box the crop's own shape, so nothing is stretched. The preview switches to `object-view-box: inset(...)` (Chromium 104 and later; WebView2 and our test Chrome have it), and if that turns out to be missing it falls back to a wrapper `<div>` with `overflow:hidden` and the picture inside moved and enlarged. Player fixes this in slice P1, with a test.

### How sameness is tested
1. **Numbers (core, fast, many):** `layers_at` tests for every new kind: cells cover their boxes, a crop keeps its shape, the slide in/out reaches exactly 0 and 1, a character's pose is the same for the same frame however often it is asked (no clock, no random numbers: "random" jitter comes from a hash of item id and frame number).
2. **Same shapes, native against wasm (draw):** `crates/draw` has a table of 12 test poses (each built-in character, each face, sweat, tears, waddle mid-step, a bubble tail). A native test writes them to PNG. A page test (integrator's headless tool) draws the same poses in wasm at the same size, reads the canvas back and compares: at most 2/255 difference per channel on 99.5% of pixels. If tiny-skia's SIMD paths differ between native and wasm by more, both are built without the SIMD feature.
3. **Whole frames, preview against export (tester by hand):** a made-up test video of colour bars with a numbered grid (made with ffmpeg once, 10 s, kept in the test folder) and a test project with: a split left/right with a crop, a picture in picture, a character in a cell, a chat burst. For 8 chosen frames: a screenshot of the preview stage (headless, 1280x720 stage) against `t.look` of the same frame at 1280x720. Cell edges within 2 px, sampled colours within 6/255, character bounding box within 2 px. This test runs again before every merge into editor-reel.

### Speed budgets
- Preview at 60 frames a second on an RTX PC with: one split (two cells), two characters, 8 chat lines. Measured in the page: drawing a frame under 6 ms of Rust and script, no dropped frames while playing 30 s.
- Two cells showing the same video (the streamer cropped twice, or face cam and game from one stream): the preview plays **one** `<video>` and the other cell is a `<canvas>` that copies the right part of it each frame (`drawImage` with a source rectangle, in `requestVideoFrameCallback`). Two players of one file would drift apart by up to 0.12 s, which shows. If this is late, two players is the fallback.
- Export: cells of the same file at the same moment share **one** decoder (decoded once at the size the largest cell needs, at most twice the frame), and each cell is cut from it. Target: a 30 s split scene exports in at most 1.3 times the time of the same scene without the split. A character adds at most 3 ms a frame at 1080p.

---

## 1. The design, part by part

### A. Crop and split screen

**Data (crates/core/src/project.rs, only new fields and variants, all `#[serde(default)]`):**
- `Clip::crop: Crop` (new). The part of the main video used, before fit and framing. Default: nothing cut. With `Fit::Fill` the cropped part fills the frame (cut further to the frame's shape around the framing point); with `Fit::Whole` it is shown whole with the blurred copy behind.
- `What::Picture` already has `crop`. It keeps it, with the meaning above.
- `What::Split { layout: SplitLayout, cells: Vec<Cell>, gap: f32, background: String, enter: SplitMove, leave: SplitMove, length_in: Frames, length_out: Frames }` on the **Effects** lane (it changes the main picture, like a zoom). While it lasts, the main picture is not drawn full frame; it is drawn into the cells that ask for it.
- `SplitLayout`: `LeftRight`, `TopBottom`, `PictureInPicture { corner }`, `Thirds`, `Free`. A layout only gives the starting boxes; every cell's box can be moved by hand after (then it is `Free`).
- `Cell { box_: Rect, source: CellSource, crop: Crop, fit: Fit, round: f32 }` where `Rect` is x, y, width, height as parts of the frame.
- `CellSource`: `Main` (whatever main clip plays at that frame, so a split runs across cuts), `Media { media, from }` (another video or picture, its own clock from the split's start), `Colour(String)` (an empty panel for a character or chat to stand on).
- `SplitMove`: `Cut`, `Slide` (the main picture squeezes from full frame into its cell while the other cells slide in from their side), `Fade`, `Grow` (picture in picture grows from its corner).
- `Item::inside: Option<(ItemId, u8)>` (new): this character, picture, text or chat belongs to cell N of that split. It is drawn clipped to the cell and its place is counted inside the cell (0.5, 0.5 is the middle of the cell). If the split is deleted, the things inside go back to the full frame, and the Changes list says so.
- `Layer::window: Option<Rect>` (new, in layers.rs): a rectangle of the frame outside which the layer is not drawn. `LayerKey::Cell(ItemId, u8)` (new) for each cell's picture, so the page keeps one element per cell.
- `Paint::Colour` is drawn inside its box in the export (today it fills the whole canvas; every current use is full frame, so nothing changes for them).

**layers_at:** for a frame inside a split, the main clip's picture becomes one layer per `Main` cell (same paint, box and crop worked out so the crop fills the cell without stretching, `window` = the cell), `Media` cells become picture layers, `Colour` cells become colour boxes. During `length_in` and `length_out` the boxes move from/to full frame with `Ease::Soft`. Zoom, shake, grey still act on what is drawn before them, so a zoom over a split zooms the whole split. Items with `inside` are placed after the cells, clipped.

**Commands:** none new. `AddItem`, `ChangeItem`, `RemoveItems` already cover items; `ChangeClips` covers `Clip::crop`.

**Claude's functions** (crates/claude). Boxes are always `[left, top, right, bottom]` as parts of the frame, as `t.zoom({box})` already is.
- `t.crop("c12", [0, 0, 0.27, 0.36])` crops main clips (one id, a list, or undefined for all). `t.crop("c12")` with no box takes the crop away.
- `t.place(m, {at, for, crop:[...], x, y, width})`: `crop` added.
- `t.split({at, until, layout, left|right|top|bottom|main|small: cellSpec, enter, leave, gap, background})` where cellSpec is `{}` (the main video whole), `{crop:[...]}` (part of the main video), `{media:"m4", crop}`, `{colour:"#1d1b2e"}`, and any cell may also hold `character:` or `chat:` (they are made as items inside the cell). Returns `{id:"i40", cells:["i40.0","i40.1"]}`.
  Example: `t.split({at:"deleting everything", until:"it's all gone", layout:"left_right", left:{crop:[0,0,0.27,0.36]}, right:{colour:"#1d1b2e"}, enter:"slide", leave:"slide"})`
- `look(t or m, times, {grid:true})` draws a labelled 10x10 grid on the pictures, so Claude can read off a crop box (the face cam) from one small picture instead of guessing. 
- Layout presets for streams: `layout:"face_big"` (tall video: the cropped face cam on top, the game below), `layout:"pip"` (the game full, the face cam small in a corner).

**By hand:**
- Left panel, Effects tab: a "Split screen" row with five small drawings (left/right, top/bottom, picture in picture, face cam big, thirds). Click adds one at the playhead for 5 s; drag onto the Effects lane works as for other effects.
- Preview: choosing the split (in the timeline or by clicking a cell in the picture) shows each cell's outline. Drag a cell's edge to resize, drag inside to move, double-click a cell to **crop**: the whole source is shown dimmed with the crop rectangle on it, drag its edges and corners, Enter or a click outside ends it. Every drag is one undo step (`begin_drag` / `preview_drag` / `finish_drag`).
- Right panel, Details for a split: layout choice, for each cell its source (main video, a file from the list, colour) and crop as four numbers, gap, background colour, way in and out with length. Details for a main clip: a "Crop" row with the four numbers and a Reset.
- Delete removes the split (things inside go back to full frame). A crop is removed with Reset.

**Timeline:** a split is a pill on the Effects lane named "Split" with a small icon of its layout, and the same ramp marks at its ends that fades show. Things inside a cell show a thin link line to it when chosen.

### B. Little characters the agent makes itself

**Plainly, about logos:** the app ships **no** logos or characters of other companies (no Claude logo, no GPT logo, no game or brand mascots), and Claude is told not to draw imitations of them. Claude makes **original stand-ins** instead: "a nervous orange blob" for an AI, "a green box robot with a visor" for another. If the person wants a real logo or picture, they bring it in themselves (drag, paste) and it is their file and their choice; Claude can then animate it with exactly the same moves as a character (shake, sweat, waddle, a face on top). The built-in art is all our own, made in `crates/draw`.

**The smallest design that still gives range:** a character is a few flat shapes plus an optional face, and every animation is one of a few named moves or keyframes. Janky is wanted: thick outlines, flat colours, moves that snap a little.

**Data:**
- `Project::figures: Vec<Figure>` (new, project-wide so one character is used all through the video; editing it changes every use). `FigureId` shown as `f1`.
- `Figure { id, name, parts: Vec<Part>, face: Option<Face>, picture: Option<MediaId>, outline: Option<String> }`.
  - `Part { shape: Shape, fill: Option<String>, line: Option<String>, width: f32, tag: PartTag }`.
  - `Shape`: `Rect { x, y, w, h, round }`, `Ellipse { x, y, w, h }`, `Poly(Vec<(f32,f32)>)`, `Line { x1, y1, x2, y2 }`. Coordinates in the character's own square, -1 to 1, y down.
  - `PartTag`: `Body`, `Head`, `ArmLeft`, `ArmRight`, `LegLeft`, `LegRight`, `Other`. Moves use the tags: a waddle swings the legs, a bob moves the head, a wave lifts an arm.
  - `Face { x, y, size, eyes: Eyes, colour }`. `Eyes`: `Dots`, `Round`, `Square`, `Visor`. The mouth and brows come from the expression.
  - `picture`: a picture from the person's media list used as the body (a pasted logo, a photo). Parts and face are drawn on top of it if given.
- Built-in starting characters, all original, each one `Figure` made by a function in core: `blob` (round body, little legs), `bot` (box body, antenna, visor), `bean` (tall rounded body, arms), `block` (blocky guy: square head on square body, stick arms and legs). Claude picks one with `like:` and changes colours and parts.
- `What::Character { figure: FigureId, place: Place, flip: bool, face: Expression, faces: Vec<(Anchor, Expression)>, moves: Vec<Move>, path: Vec<Key>, say: Option<Bubble>, enter: Motion, leave: Motion }` on the **Overlay** lane.
- `Expression` (8): `Calm`, `Happy`, `Laugh`, `Scared`, `Angry`, `Sad`, `Shocked`, `Dead` (x eyes). Each is a mouth shape, brow angle and eye change, drawn by `crates/draw`.
- `Move { kind: MoveKind, from: Anchor, until: Option<Anchor>, strength: f32 }`. `MoveKind` (8): `Shake` (fast small jitter, stress), `Bob` (up and down, talking or idle), `Waddle` (side tilt plus swinging legs, for walking), `Bounce` (hops, squash on landing), `Spin`, `Sweat` (drops from the head that fall and fade), `Tears`, `Steam` (puffs from the head, angry).
- `Key { at: Frames, x, y, size, turn }` with `Ease::Soft` between keys. `walk:{from:[x,y], to:[x,y]}` is a short way to write two keys plus `Waddle`.
- `Bubble { text, from: Anchor, length: Frames, kind: Talk|Think|Shout }`. The words are a text picture (engine, as titles) with a white background and black outline; the tail is a small triangle drawn by `crates/draw`, pointing at the character.
- Props, also on Overlay: `What::Prop { kind: PropKind, place, moves, enter, leave }`. `PropKind` (10, emoji-like, our own drawings): `Sweat`, `Tear`, `Exclaim`, `Question`, `Anger` (the cross vein), `Heart`, `Star`, `Skull`, `Fire`, `Zzz`. These also work on any part of the picture: a sweat drop on the streamer's face cam.
- `What::Picture` gets the same `moves`, `path` and an optional `face: Option<(Face, Expression)>` (new, `#[serde(default)]`), so the person's own pictures animate the same way: a pasted logo can shake and sweat and get googly eyes.

**layers_at:** a new `core/src/figure.rs` works out a `Pose` for the frame: place after the path and moves (all from frame number and item id; jitter from a hash, never random), the expression showing, each tagged part's turn and lift, the positions and fade of up to 12 drops, the bubble's place. It gives `Paint::Figure { figure: FigureId, pose: Pose }` with a box (character size), plus a `Paint::Text` layer for the bubble words placed by the bubble. Props give `Paint::Prop { kind, pose }`.

**crates/draw (new crate, pure Rust, tiny-skia only):** `draw_figure(&Figure, &Pose, width_px, height_px) -> Pixmap`, `draw_prop(PropKind, &Pose, w, h) -> Pixmap`. No files, no fonts. Used by `crates/media/src/render.rs` (export and `t.look`) and by `ui/player` (wasm). A character whose `picture` is a media file: the drawer gets the decoded picture handed in (export: the decoder it already has; preview: the `<img>` is drawn into the canvas first by the page, then the shapes are drawn over it by the wasm drawer into the same pixels).

**Claude's functions:**
- `character({name, like, colour, outline, eyes, parts, picture})` makes or changes a project character, returns its id. Parts are short arrays: `["ellipse", x, y, w, h, "#colour", "tag"]`, `["rect", x, y, w, h, "#colour", "tag", round]`, `["line", x1, y1, x2, y2, "#colour", "tag"]`, `["poly", [[x,y],...], "#colour"]`.
  Example: `const nervy = character({name:"Nervy", like:"blob", colour:"#f28c28"})`
  Example with parts: `character({name:"Boltz", like:"bot", colour:"#3fbf6a", parts:[["line",0,-1,0,-1.4,"#222"],["ellipse",0,-1.45,0.2,0.2,"#ff4040"]]})`
- `t.character(nervy, {at, until, x, y, size, flip, face, faces:[["words or time", "dead"]], moves:["shake","sweat"], walk:{from:[-0.1,0.8], to:[1.1,0.8]}, path, say:{text, at, for, kind}, enter:"pop", leave:"pop", in:"i40.1"})` returns the item id.
  Example: `t.character("Nervy", {at:"wait what", for:3, x:0.8, y:0.75, size:0.25, face:"shocked", moves:["bounce"], say:{text:"did he just...", at:"wait what"}})`
- `t.prop("sweat", {at, for, x, y, size})`. Example: `t.prop("exclaim", {at:"no way", for:1, x:0.15, y:0.12})`.
- `t.animate("i12", {moves, path, walk, face})` adds moves to a picture or character already placed. Example: `t.animate("i12", {moves:["shake","sweat"], face:"scared"})` on the person's pasted logo.
- `characters()` lists the project's characters and the built-in starting ones, one line each.

**By hand:**
- Left panel: a **Characters** section (in the Effects tab, under Split screen): the four built-in starting characters, the project's own characters, and props. Click adds at the playhead for 3 s on the Overlay lane; drag onto the timeline works.
- Preview: click the character to choose it; drag to move, corner to resize, the round handle to turn; double-click the bubble to type its words in place. The same handles work for pictures, props and text (one handle set for every thing on top).
- Details for a character: which character, face (8 small buttons), moves (tick boxes for the 8, each with strength), walk from/to (two "pick in picture" buttons), flip, bubble text and kind, way in and out. A button "Change this character everywhere" opens the character's colours and parts (colour fields, eyes choice, a list of parts with delete and colour; adding new shapes by hand is cut for this round: see section 3).
- Details for a picture: the same moves and face rows, so a person can make their own logo sweat.
- Delete removes the use; a project character with no uses stays in the Characters list until the person removes it there.

**Timeline:** a pill on the Overlay lane with the character's small drawing at its start (drawn by `crates/draw` in the page at 24 px) and its name; face changes as small ticks inside the pill.

### C. Chat reactions

**Data:** `What::Chat { lines: Vec<ChatLine>, style: ChatStyle, place: Place, size: f32, every: Frames }` on the **Text** lane. `ChatLine { name: String, colour: Option<String>, text: String, after: Option<Frames> }`. `ChatStyle`:
- `Rise`: a column like a stream chat. New lines come in at the bottom and push the others up; a line fades out at the top after 7 lines or 4 s.
- `Pop`: each line pops up at its own place in the box (place from a hash of the line), stays 1.5 s, pops away.
- `Burst`: many lines quickly (default `every` 0.25 s), rising fast, for a big moment.

A line is drawn as one text picture: the name in its colour and bold, a colon, the words in white, on a dark see-through rounded background. Colour: given, or picked from a fixed palette of 12 by a hash of the name, so the same name always has the same colour. Names: given by Claude, or `"auto"`, which takes the next made-up name from a built-in list of 200 invented handles (never real people's handles). Lines are one line only, cut with "..." at 40 characters, so `layers_at` knows each line's height without drawing it (line height = size x 1.35).

**Words:** `TextPicture` (crates/messages) gets `lead: Option<(String, String)>` (a first word and its colour), `one_line: bool`, `round: f32`. `editor_playback::text::draw` draws them. Both sides use it, so chat looks the same.

**layers_at:** expands a chat into one `Paint::Text` layer per visible line, `LayerKey::Line(ItemId, u16)`, positions and fades worked out in core.

**Claude:** `t.chat({at, for, lines:[["name","text"], "text only (auto name)"], style:"rise|pop|burst", place:"left|right|middle|box:[l,t,r,b]", every, in:"i40.1"})`.
Example: `t.chat({at:"it's all gone", style:"burst", place:"middle", lines:["LMAO", ["pixelgoblin","he's cooked"], "F", "KEKW", ["notabot42","claude did nothing wrong"]]})`

**By hand:** left panel, Text tab: a "Chat" row with the three styles. Preview: drag the chat box, resize it. Details: the lines as an editable list (name, colour dot, words; add, delete, drag to reorder), style, speed, size. Double-click a line in the preview to type in it.

**Timeline:** a pill on the Text lane, "Chat 6", with a tick for each line.

### D. Story first

**What goes wrong today** (the founder's 8.5 h test and the Sonnet run, `<scratch>/xqc/notes.md`): `guide("story")` works stretch by stretch and defines good as setup, payoff and breath; `guide("edit")` says none to three effects; `outline()` counts "fun" words, which pulls toward punchlines. Nothing asks Claude to say what the video is about or to build acts over the whole recording. It read about 25% of the 46,000 words through narrow windows and picked punchlines first; a story came only after the person complained.

**The flow:**
1. **Understand the whole recording, cheaply.** Three levels of reading, in one or two scripts:
   - `outline(m, {story:true})`: one line per 10 minutes (51 lines for 8.5 h, about 3,000 tokens). Each line: words count, the rarest words (topics, already in `words::outline`), **what they say they are doing** (sentences with "I'm gonna / let's / we need to / the plan / I want to / how do I"), **how it went** (sentences with "it works / it doesn't / finally / we did it / I give up / what the"), laughs, and long quiet (AFK). The word "fun" goes; it becomes "laughs N", a fact, not a ranking.
   - `skim(m, from, to)` (new): one whole sentence per minute, the loudest or most-reacted one, at most 3 hours per call. For the parts the outline does not make clear. 8.5 h at one sentence a minute is about 10,000 tokens; Claude skims only what it needs.
   - `words(m, from, to)`: the full words, only around the beats it will cut (now returns plain text, not a list).
   Expected cost to understand 8.5 h: about 15,000 to 20,000 tokens, against about 60,000 to read every word and about 25% coverage today.
2. **Write the story where the person can see it.** `Timeline::story: Option<Story>` (new, core), set with `Command::SetStory`, one undo step like everything else:
   `Story { premise, goal, ending, length_goal: Frames, acts: Vec<Act>, threads: Vec<String> }`, `Act { name, from: (MediaId, Ticks), to: Ticks, change: String, beats: Vec<Beat> }`, `Beat { at: Ticks, what: String, kind: Setup|Turn|Payoff|Breather }`. `threads` are running jokes and callbacks.
   Claude: `t.story({premise, goal, ending, length:"20:00", acts:[{name, from, to, change, beats:[["2:10:05","first build fails","turn"]]}], threads:["the crate sound"]})`; `t.story()` reads it back in a few lines.
   The person sees it in a new **Story** tab in the left panel: premise, goal, ending, and the acts as a list (click an act to jump to its place in the raw footage; edit any line; delete a beat). On the timeline, acts show as named coloured bands on the row above the raw footage, and over the reel where their slices are.
3. **Stop and ask** (unless told "just make it"): five lines, the plan is on the Story tab, cut to it or change it.
4. **Cut to the plan, stretch by stretch,** as today (`t.stretch`, slices, `t.done`), because the reel on the left and raw footage on the right is how the founder wants to watch. The plan says, for each stretch, which beats it gives. Each act opens with the line that tells a stranger what is happening now and ends on a turn or a result.
5. **Breaths and fills between acts:** a breather moment, a title card, a split screen with a character reacting, a chat burst. Dull but needed stretches (the build that takes 40 minutes) become a short montage with a label, not a cut to nothing.
6. **At the end:** play through with `t.check()`, offer a cold open, end on the story's ending. Export only when asked.

**Exact new guide texts** (replace `crates/claude/src/guide_story.txt` and line 5 of `guide_edit.txt`; the test `the_two_guides_are_the_words_of_the_plan` is updated with them; new `guide_creative.txt` for `guide("creative")`):

guide_story.txt:
```
STORY FIRST: a long recording becomes one video with a story, not the best moments in a row.
1. Do not ask what you can assume. Say in one line what you assume: mood, and length (about a tenth of the recording, at most 25 minutes, unless the person said).
2. Understand the whole recording before you cut anything. outline(m, {story:true}) gives one line per 10 minutes: topics, what they say they will do, how it went, laughs, quiet. It asks for the words it needs and says how long they take; call again until it is complete. Then skim(m, from, to) the parts you do not understand yet. Read words() only around the moments you will cut.
3. Find the story: who this is and what they set out to do (the premise), what is at stake (the goal), 3 to 6 acts where something changes, and how it ends (did they make it, and the last good line). Note running jokes and things that come back.
4. Write it down with t.story({...}). The person sees it in the editor. Tell them in five short lines and ask: cut to this plan, or change it? Then stop and wait. If they said "just make it" or "do all of it", go on.
5. Cut act by act with t.stretch() and guide("edit"). Each act opens with the line that tells a stranger what is happening now, and ends on a turn or a result. Leave out what does not move the story, however funny, unless it is a breather between acts.
6. Between acts and over dull stretches the story needs, be creative: a split screen, a little character reacting, a chat burst, a title card, a quick montage with a label. guide("creative").
7. After each act: two or three sentences on what is in it and what you left out, then ask and stop.
8. When nothing raw is left, play it through with t.check(). Offer a cold open. End on the story's ending. Export only when the person asks for it.
```

guide_edit.txt, line 5 becomes:
```
5. Effects: few in a slice, each for one reason. A slow push in builds up to a line. A snap zoom or a sound lands on the turn, after the words, never over them. A label only if the joke is lost without it. Creative fills (split, character, chat) go between beats, not over the punchline. Unsure? Leave it out.
```
and a new line 9: `9. Never export unless the person asks for it in this chat.`

guide_creative.txt:
```
CREATIVE: split screens, little characters, chat. Each one tells a joke or a reaction; never decoration.
1. Split: t.split({at, until, layout:"left_right", left:{crop:[l,t,r,b]}, right:{...}}). Find a crop with look(t, ["time"], {grid:true}). Streams switch between a corner face cam and a full face cam: look at each place you split.
2. Characters are your own drawings: character({name, like:"blob|bot|bean|block", colour}). Never draw or name another company's logo or mascot; make an original stand-in (a nervous orange blob for an AI). If the person wants a real logo, they add the picture; t.animate() it.
3. A character reacts to what is said: face changes on the words, shake and sweat when it goes wrong, waddle across for a pause. Same character, same name, all through the video.
4. Chat: short lines, a few words each, like real chat. t.chat({at, style:"burst"}) on the big moment, "rise" for a running reaction. Made-up names or "auto".
5. At most one creative fill a minute. Never cover the face or the words on screen: check() warns.
```

**Words for all of it:** understanding 8.5 h needs the words of all 8.5 h. Measured in IMPORT_SPEED.md: about 28 minutes of Whisper for this file on the RTX 3060 with one Whisper. "Words only on request" still holds: `outline(m,{story:true})` is the request, and it says plainly "Getting the words of all 8 h 35 min, about 28 minutes. Call again." Claude tells the person the wait. (Question 1 for the founder.)

### E. Small fixes found today

| Fix | Owner | Where |
|---|---|---|
| Claude can stop an export: `stop("j1")` (and `jobs()` lists the stop) calls `MediaRoom::cancel` | Claude side | crates/claude host.rs, prelude.js, commands.rs |
| A stopped export says "Cancelled", never "Failed". In export.rs (around line 185) the end state checks only `cancelled.contains(job)`, not `self.cancelled(job)`, which also counts the app stopping; and an error with code `cancelled` is not looked at. Use both. Test: cancel at 10%, stop the app at 10%, both say Cancelled | player | crates/media/src/export.rs |
| Exports never larger than the footage unless asked: `t.export()` defaults to the source size (today it defaults to 1080p, edits.rs line 246, which blew 720p up); "1080p" or "720p" are a most, not a must; `{upscale:true}` to go above. `output_size(SameAsVideo)` uses the largest main video by time used, not the first clip | Claude side (default), player (output_size) | edits.rs; media/export.rs |
| "The encoder stopped early" at 47% on the 8.5 h edit: find and fix (likely the encoder's input pipe closing on a slow frame) | player | crates/media/src/export.rs |
| Claude never exports unless the person asks: the guide lines above, and `t.export` answers with a reminder line if `person_asked` was not set in this call | Claude side | guides, edits.rs |

---

## 1b. Tool fixes from the 8-hour test (Sonnet 5.5 run, 17 December)

That run: 55 turns, 67 tool calls, 17 min 45 s, 6.6M cached tokens read. Each fix with its owner. "Claude side" = crates/claude (see section 3 for who that is).

| # | Problem seen | Fix | Owner |
|---|---|---|---|
| T1 | `t.add` with a time as `to` cut at the start of the last line: about 50 of 60 moments ended mid-sentence | A time given as `from` snaps back to the start of its sentence, `to` forward to the end of its sentence (the safe cut places in `core/words.rs`). The answer says "to moved to 1:02:07.4, end of sentence". `{exact:true}` keeps the time | core (snap helper), Claude side (use it) |
| T2 | `t.trim("c847", {end:"release"})` found a "release" hours away and made a 0.0 s clip, no warning | Words in `trim` are searched only inside the clip's own footage plus 60 s each side; not found there is a clear refusal; a trim that leaves under 0.5 s is refused | Claude side |
| T3 | `words()` gave a list, so `.replace` failed and joining was needed | `words()` and `skim()` return one plain string. `t.add` answers get a `toString` that prints one line | Claude side |
| T4 | Common phrases hit `words_found_twice` again and again | When there is a `near`, a `slice`, or the clip being worked on, take the one nearest that and say which. Refuse only when there is no clue | Claude side |
| T5 | `t.add` only appends: no insert by time | `t.add(m, {..., order:"recording"})` puts the moment where it belongs by its time in the recording among the reel's clips; also `{before:"c3"}` | Claude side (core `Insert` already takes a place) |
| T6 | Four leftover edits stayed in the project: no tool removes an edit | `remove_edit("t2")` moves an edit to the bin (`DeleteTimeline` already does this; the person can restore it) | Claude side |
| T7 | `check()` looked stale after `undo()` | Find it: probably the check cache keyed on the timeline id, not the project version. Test: change, check, undo, check gives the earlier answer | Claude side |
| T8 | `wait_for` kept moving to the background | Fine by design (240 s limit), but the answer says "still running, 47%, about 3 min left; call wait_for("j1") again", and `jobs()` shows the same | Claude side, player (time left) |
| T9 | The stream burns its own captions near the bottom; labels at y 0.75 collided | `project()` names it once per file: "m2 shows its own captions at y 0.80 to 0.95" (from `Facts::words_on_picture`). `t.text` and `t.chat` move out of that band by default, and `check()` warns when something covers it | player (fact), Claude side (defaults), core (warning) |
| T10 | The stream switches between a corner face cam and a full-screen face cam, so one zoom aim was wrong half the time | `scenes(m, from, to)` (new): the picture changes of a stretch from the small pictures already made: "0:00 to 2:58 layout A, 2:58 to 3:40 layout B", each with a picture on request. Plus `look(..., {grid:true})`. `t.zoom` and `t.split` warn when their crop or aim spans two layouts | player (picture changes from sheets), Claude side |
| T11 | 106 jump-cut warnings left standing | `check()` groups warnings of one kind into one line with one fix: "106 jump cuts: t.reframe(undefined,{alternate:true}) hides most". `t.hide_jumps()` does that fix | core (grouping), Claude side |
| T12 | `outline` at "fun" counts pulled toward punchlines; no way to read the whole cheaply | Section D: `outline(m,{story:true})`, `skim()` | core (`words::outline` gets goal and result sentences), Claude side |

`execute.txt` is capped by a test at about 1,100 tokens and has about 20 bytes left. The new commands go into `commands.rs` (found by `search`), and `execute.txt` gets one line, paid for by shortening others: `Creative: t.split, character(), t.character, t.chat, t.prop (guide("creative")). Story: outline(m,{story:true}), skim, t.story.` The test that every sandbox command is in `commands.rs` keeps everyone honest.

---

## 2. Worked example: the founder's scene

xQc on the left yelling, an original stressed character on the right shaking and sweating, chat popping in the middle. The edit is "xQc Vibe Coding", the moment is already on the reel. Claude does it in two calls: one look, one script.

Call 1, find the face cam at that moment:
```js
const t = timeline("xQc Vibe Coding");
return look(t, ["deleting everything"], {grid:true});
```
(The picture shows the face cam in the top left corner, from 0 to 0.27 across and 0 to 0.36 down.)

Call 2, the scene:
```js
const t = timeline("xQc Vibe Coding");
// Made once; used again later in the video by name.
const nervy = character({name:"Nervy", like:"blob", colour:"#f28c28", outline:"#1a1a1a"});

const at = "why is it deleting everything", until = "it's all gone";
const s = t.split({
  at, until, layout:"left_right", gap:0.01,
  left:  {crop:[0, 0, 0.27, 0.36]},           // the face cam, enlarged
  right: {colour:"#1d1b2e"},                   // a panel for Nervy
  enter:"slide", leave:"slide"
});

t.character("Nervy", {
  at, until, in: s.cells[1], x:0.5, y:0.6, size:0.6,
  face:"scared", moves:["shake", "sweat"],
  faces:[["it's all gone", "dead"]],
  say:{text:"not the database...", at:"deleting everything", for:2.5, kind:"talk"},
  enter:"pop", leave:"pop"
});

t.chat({
  at:"deleting everything", for:4, style:"burst", place:"middle",
  lines:["LMAO", ["pixelgoblin","he's cooked"], "F", "KEKW",
         ["notabot42","claude did nothing wrong"], "rip prod"]
});

const c = t.check({at, until});
return {split: s.id, heard: c.heard, warn: c.warnings};
```
What the person sees: at "why is it deleting everything" the stream squeezes to the left half and turns into the enlarged face cam while a dark panel slides in on the right; Nervy pops in, shaking, sweat flying, says "not the database..." in a bubble; six chat lines burst up the middle; on "it's all gone" Nervy's face goes to x eyes; then everything slides back to the full stream. On the timeline: a Split pill on Effects, a Nervy pill on Overlay, a "Chat 6" pill on Text, all chosen-able and deletable. About 1,200 tokens for both calls.

---

## 3. Slices of work

### Who owns crates/claude this round
OWNERS.json gives `crates/claude` to core, but PRODUCT_DECISIONS ("No work done twice") gives Claude's tools to the Claude engineer, who also built the bridge. Core has the biggest load here (all the new types and `layers_at`), so **the bridge engineer takes crates/claude for this round** ("Claude side" below). The integrator changes OWNERS.json to say so before anyone starts. If the founder prefers otherwise, core does both and the Claude-side slices move one day later.

Who owns what (unchanged otherwise): core = crates/core, crates/desk; player = crates/media, crates/playback, ui/player; timeline = ui/timeline **plus the new crates/draw** (it is a drawer of shapes like the timeline canvas, and player is already full); left = ui/kit, ui/panels/src/left; right = ui/panels/src/right, ui/shell; integrator = messages, engine, desktop, ui/state, Cargo files.

### The slices

**K0. Types day (core, first half day, before everything).** Big in effect, small in code. All new types in project.rs and layers.rs at once, with defaults and serde defaults, `What::fits` for the new kinds, `apply` accepting them through `AddItem`/`ChangeItem`, and `layers_at` returning nothing for them yet. Old projects open unchanged (test). Everyone then builds against real types.
Files: crates/core/src/project.rs, layers.rs, command.rs (`SetStory`, `AddFigure`, `ChangeFigure`, `RemoveFigure`), apply.rs.
Done: `cargo test -p editor-core` passes; an old project file reads the same.

**I0. Roads (integrator, first half day, alongside K0).** Add `crates/draw` to the workspace (empty crate, tiny-skia, builds native and wasm32); `TextPicture` gets `lead`, `one_line`, `round`; OWNERS.json update; the headless tool gets "read a canvas's pixels" for the draw sameness test; make the test video of colour bars with a numbered grid (10 s).
Files: Cargo.toml, crates/messages/src/request.rs, crates/engine (test tool), OWNERS.json.
Done: `cargo check` for native and wasm targets with the empty crate.

**Wave 1: crop and split (days 1 to 2). Visible first.**
- **K1 core: crop and split in `layers_at`.** Cells, `window`, slide/fade/grow in and out, `Clip::crop` with fill and whole, items `inside` a cell, split over a cut, deleting a split frees what is inside. `layer_under(layers, x, y)` for clicking things in the picture. Files: layers.rs, new core/src/split.rs. Tests: numbers for every layout and both ends of each way in and out; a crop never stretches; a split across three cuts uses each clip's footage.
- **P1 player: draw it in both.** Preview: wrapper element for `window`, `object-view-box` for crop (fixes the existing mismatch), one `<video>` plus canvas copies for cells of the same file, `Paint::Colour` inside its box. Export: `window` clip in `place`, Colour in its box, shared decoder for cells of one file, decode size from the crop. Files: ui/player/src/scene.rs, pure.rs, player.rs; crates/media/src/render.rs. Tests: `layer_css` unit tests; render unit tests (a cell is clipped, a shared decoder decodes once); the whole-frame sameness test (section 0) on the split and picture-in-picture frames; speed: 30 s split export at most 1.3x.
- **C1 Claude side: `t.crop`, `t.split`, `crop` in `t.place`, `look(...,{grid:true})`** (the grid is drawn by player in `sheet.rs`: P1 adds one parameter), commands.rs entries, execute.txt line. Files: crates/claude edits.rs, host.rs, prelude.js, commands.rs, execute.txt. Tests: sandbox tests for each; a refused crop outside 0..1; search finds them.
- **TL1 timeline: Split pill** with layout icon and ramps; link line from inside things. Files: ui/timeline/src/scene.rs, draw.rs. Tests: `scene.rs` hit tests for the new block kinds.
- **R1 right: Details for split and clip crop; preview handles for things on top and cells; crop mode.** One handle set for every thing on top (pictures, text, cells, later characters and chat), built on `layer_under`. Files: ui/panels/src/right/preview.rs, panel.rs, new right/creative.rs. Tests: each control changes the saved project by one step (as the panels contract says).
- **L1 left: Split screen row in the Effects tab.** Files: ui/panels/src/left/effects.rs. Done when a click adds a split at the playhead and a drag onto the lane works.
- Alongside, touching only their own files: **C0 Claude side: story and tool fixes** (T1 to T8, T11 Claude parts, T12 Claude parts, E Claude parts, the three guide texts; `outline(story)`, `skim`, `t.story`, `remove_edit`, `stop`). **P0 player: export fixes** (cancelled not failed, output size, the encoder stopping early) and the T9 fact, in crates/media only. **K0b core: `SetStory`, sentence snap helper, check grouping (T11), the covering-captions warning (T9), outline goal/result sentences (T12)** after K1.

**Wave 2: characters (days 2 to 4). The big one.**
- **K2 core: figures and pose.** `core/src/figure.rs`: the four built-in characters, `Pose` from moves, path, faces, bubble, props; deterministic jitter; `Picture` with moves and face. Tests: same pose for the same frame from any order of asks; waddle walk reaches its end exactly at its end; sweat drops are inside the frame; a character inside a cell is clipped to it.
- **D2 timeline (crates/draw): the drawer.** Shapes, outlines, the 4 eye kinds, 8 expressions, 10 props, bubble tail, drawing over a handed-in picture. Native PNG golden tests for the 12 test poses (looked at by a person once, then kept). Native against wasm comparison (section 0, test 2). Files: crates/draw only.
- **P2 player: use it.** Export: `Paint::Figure` and `Paint::Prop` in render.rs. Preview: a `<canvas>` entry kind in scene.rs, drawn by `crates/draw` in wasm each frame, sized to its shown size. Files: render.rs, scene.rs, pure.rs. Tests: whole-frame sameness on the character frames; speed: 2 characters at 60 frames a second in the page.
- **C2 Claude side: `character()`, `t.character`, `t.prop`, `t.animate`, `characters()`, guide("creative").** Tests: the founder's scene script (section 2) runs in a test project and `t.look` shows the character (checked by colour counts in the right half, not by eye).
- **TL2 timeline: character and prop pills** with the small drawing (uses crates/draw, which the same engineer owns).
- **R2 right: Details for character, prop, and moves/face on pictures.** **L2 left: Characters section** (built-in, the project's own, props).

**Wave 3: chat (days 4 to 5). Small after wave 2.**
- **K3 core: `What::Chat` in `layers_at`** (rise, pop, burst; made-up names list; colour by hash). Tests: a line's place over time; at most 7 lines shown; one line per name colour.
- **P3 player: `lead`, `one_line`, `round` in `text::draw`** (crates/playback/src/text.rs). Tests: a long line is cut with "..."; the name colour is in the picture.
- **C3 Claude side: `t.chat`.** **TL3: chat pill with ticks.** **R3: chat Details with the editable list.** **L3: Chat row in the Text tab; the Story tab** (premise, goal, ending, acts; click an act to jump; edit lines).

**Testers (from day 2 on, then days 5 and 6).**
- **Tester by hand:** for each new thing, in a headless page on its own port with its own project copy: add from the left panel, choose in timeline and in the picture, move, resize, crop, edit text, Delete, Ctrl+Z, and check the saved project after each. Run the whole-frame sameness test before each merge. Never play sound.
- **Tester with Claude:** a fresh Claude with only `search` and `execute`: (1) the founder's scene from a one-line ask ("put xQc on the left yelling and a scared made-up character on the right, with chat going nuts"), counting tokens and calls; (2) story first on the 8.5 h stream from "make me a video of this stream": must write a `t.story` plan and stop to ask before cutting, must read through `outline(story)` and `skim`, and the tokens to the plan are counted (target: under 25,000 on top of start-up); (3) the 8-hour test fixes T1 to T12, each with a script that failed before.
- **Integrator:** merges in this order each evening: core, then draw, then player, then Claude side, then timeline, left, right. Full tests, wasm build, release, the hidden-page check. Commits only when no merge is half done.

### What can run at the same time
Different owners never touch the same files (OWNERS.json), so within a wave all of K, P, C, TL, R, L run together once K0 has landed the types. What must wait:
- Everyone waits for K0 and I0 (half a day).
- P1 needs K1's numbers to test against, but can build the drawing (window, Colour box, crop fix) from the K0 types at once.
- D2 (crates/draw) needs only K0's `Pose` and `Figure` types: it starts on day 1 alongside wave 1, which pulls characters forward.
- R1's handles need K1's `layer_under`; it starts with Details first.
- C0 (story, tool fixes) and P0 (export fixes) touch nothing the waves touch except crates/claude and crates/media, whose owners do them in their quiet hours of wave 1.
- Same-file conflicts that stay: core's K1, K2, K3 all touch layers.rs (one person, in order); the Claude side's C0 to C3 all touch commands.rs, prelude.js, edits.rs, execute.txt (one person, in order); player's P0 to P3 touch render.rs and export.rs (one person, in order).

### Risky or big
- **Big:** K2 plus D2 plus P2, characters. The drawer, the poses and the wasm canvas path are all new. This is why D2 starts on day 1.
- **Risky:** native against wasm pixel sameness in tiny-skia (SIMD). Fallback: build both without SIMD; a few percent slower.
- **Risky:** one video plus canvas copies for same-file cells in the preview. Fallback: two players, accepting small drift.
- **Risky:** `execute.txt` has no room. Every new word there must be paid for by cutting another.
- **Risky:** story first on 8.5 h needs about 28 minutes of Whisper before the plan. Claude must say so, and the Words progress must never sit still.
- **Bug already in the code:** crop means different things in preview and export (section 0). Fixed in P1.
- **Big for testers:** the whole-frame sameness test needs a stable headless stage size and a test video; I0 makes them on day 1.

### What to cut if time is short (in this order)
1. Pop style chat (keep Rise and Burst).
2. `scenes()` layout detection (T10): keep the grid on `look`, which covers most of it.
3. Editing a character's parts by hand (keep colours and eyes; Claude can still make any shape).
4. Bubbles (a text pill next to the character does the job).
5. Props beyond Sweat, Tear, Exclaim, Question.
6. Path keyframes beyond `walk` from and to.
7. Canvas copies for same-file cells (two players instead).
8. Story bands on the timeline (keep the Story tab).
Never cut: crop, split, `t.character` with shake/sweat/waddle and faces, `t.chat` rise and burst, story first with `t.story`, the export fixes, the sameness test.

---

## 4. Questions for the founder

1. **Words for the whole recording at the start of a story.** Story first on an 8.5 h stream needs all its words: about 28 minutes of Whisper on your card. Claude would ask for them when it starts and say how long it takes. *Recommendation: yes, Claude asks for all words when it builds a story, says the wait in one line, and reads the outline of what is ready while it waits.*
2. **How long the story video should be by default.** *Recommendation: about a tenth of the recording, at most 25 minutes, said out loud by Claude in its first line so you can change it.*
3. **Chat names.** We cannot read the real Twitch chat of a VOD (no files, nothing online). *Recommendation: made-up names from our own list, or names Claude writes; real chat later, if you want it, as a file the person adds.*
4. **Characters we ship.** Four original starting characters (orange blob, green box robot, bean, blocky guy) and ten props, all our own drawings; no other company's logo or mascot, and Claude is told never to imitate one. A person can add a real logo picture themselves and animate it. *Recommendation: yes, as written.*
5. **How much creative fill.** Your earlier rule says effects must earn their place; now you want characters and chat all through the video. *Recommendation: at most one creative fill a minute, each one tied to a line or a reaction, and `check()` warns when something covers the face or the words on screen.*

---

## Decisions by core (K0 and K1, 17 December)

Where the plan was unclear, or met the real code. Everything here is in `crates/core`; the tests are `crates/core/tests/creative.rs`.

**Names.** The plan's `Part` is `FigurePart` and its `Shape` is `FigureShape` (both names were taken). `Drop` is `Droplet`. New types live in `core/src/creative.rs` and are re-exported from `editor_core`. `Rect` is x, y (top left), width, height; a `Layer` still uses its middle. In a `FigureShape`, `x`/`y` of rectangles and ellipses are their middle.

**Commands.** `SetStory { timeline, story: Option<Story> }` (None takes it away). `AddFigure`, `ChangeFigure`, `RemoveFigure { figure, with_uses }`: removing a character in use is refused (`in_use`) unless `with_uses`, which removes its uses too. Figures are in `Project::figures` and undo is a new `Change::Figures`. `ClipChange::crop: Option<Crop>`; `Some(Crop::default())` is Reset. There is still no command for splits, characters, chat or props: they are `AddItem`/`ChangeItem`/`RemoveItems`. A crop is refused (`bad_crop`) when a side is below 0 or under 2% of the picture is left.

**Crop.** `Crop` keeps its meaning (how much is hidden at each side). `Layer::crop` is the part that is shown and the layer's box has that part's own shape: no stretch anywhere. A cell's crop is counted on what the main clip shows after its own crop (`Crop::then`), so reading a box off `look(..., {grid:true})` is right.

**Split.**
- The split is the highest-row `What::Split` on screen; the main picture is not drawn full frame while it shows (except under a `Fade`, where it stays behind until the cells are in). Its background is a `Paint::Colour` with `LayerKey::Item(split)`, then the cells in order: `LayerKey::Cell(split, n)`, and `LayerKey::CellBehind(split, n)` for the blurred copy of a `Fit::Whole` cell.
- `Layer::window` and `Layer::round` (corner, as a part of the frame's height) are new. Zoom, shake and grey act on windows too.
- A cell with `CellSource::Colour` is a `Paint::Colour` layer with its box and window. Cells whose box has no size yet (a `Grow` at its first frame) are not drawn.
- Slide: main cells go from full frame (with the clip's own crop) to the cell box and crop; other cells slide from the frame edge they are nearest. Grow: every cell that is not the whole frame grows from the corner of its box nearest a frame corner (a picture in picture keeps the big picture still). Fade: cells at their place, opacity 0 to 1 over the full picture. Cut: no in-between. Both ends are exact: the first frame of the way in and the last of the way out look like no split.
- Cell fit uses the cell's own `fit` all the way, not the timeline's.
- Things with `inside`: place, width and text size are scaled by the cell's width, and they are drawn after the effects, so a Zoom over a split zooms the cells but not what stands in them (plan: "placed after the cells"). They are not drawn where their split is not showing, and `check()` says so (`WarningKind::Creative`). Removing a split moves them to the full frame at the same spot on screen (`apply::leave_cell`) and puts a note in `Made::notes`; a cell that is gone otherwise just frees them. CopyTimeline and Paste keep `inside` pointing at the copy.
- Presets: `SplitLayout::boxes(gap)` and `starting_cells(gap)`. A picture in picture is 0.3 of the frame in each direction, 0.03 from the edges. The Claude presets `face_big` and `pip` are for the Claude side to build from these.
- `layer_under(layers, x, y)` gives the place in the list of the topmost thing (skips blurred copies, captions, full-frame colour; ignores turns).

**Characters.** `layers_at` gives `Paint::Figure { figure, pose }` and `Paint::Prop { kind, pose }` in a square box (`height = width * frame ratio`). Done in core now: path keys, faces by anchor, enter/leave motions, the bubble words as a `Paint::Text` layer (`LayerKey::BubbleText`) with white background. **Not done (K2):** `moves`, drops, part turns: the pose is a resting one; the bubble tail (the page needs a `Paint::Bubble` or the draw crate draws it from the text layer's box, K2 decides). `Pose`, `PartPose` and `Droplet` are defined for D2 to draw against. `Figure::built_in(like, colour)` makes the four starting characters (`figure::BUILT_IN`); `Figure::from_picture` makes a character of the person's own picture. No rule looks at what a picture shows.
- `What::Picture` has `moves`, `path` and `face`; `layers_at` uses `path` for a picture already, the rest comes with K2.

**Chat.** `Paint::Text` has three new fields (`lead: Option<(String, String)>`, `one_line`, `round`), the same as `TextPicture`. Chat lines use a dark see-through background written `#rrggbbaa` (`#000000b3`): P3's `text::draw` must read 8-digit colours. The founder's answer beats the plan: **real chat**. `ChatLog` (sorted messages: at, name, colour, text) lives in `Library::chat` beside the words, never in the project or in undo; `What::Chat::log: Option<ChatFrom { media, from, to }>` takes lines from it, and they follow the footage through cuts (a line shows when the footage under the playhead reaches it). **`layers_at` has no library, so the page and the export must call the new `layers_at_in(project, Some(&library), ...)`** for log lines; `layers_at` stays and leaves log lines out. Saving and loading the log file (one per media) is not done in core. Rise and Burst hold at most 7 lines, a line is gone after 4 s (Burst 2 s, Pop 1.5 s); a row is `size * 1.35`; `place` is the middle of the column. Written lines are cut to 40 characters with "...". Name colour: 12 colours by a hash of the lowercase name; `"auto"` takes one of 200 invented handles.

**Story.** `Timeline::story`, set by `SetStory` (acts at most 12, beats 60, running jokes 20; text cut at 400 characters; beats kept in time order). Acts must end after they start and name a file in the project.

**check() (founder's answers).** No length rule. `WarningKind::Creative` is a gentle warning, never an error, for: a split shorter than its way in and out together; a thing inside a split that outlasts it; creative fills (split, character, chat) closer than 15 s (half the 30 s guide), one warning per run; an edit over 2 hours; a story whose length is not shorter than its recording, or over 2 hours. Nothing looks at what an imported picture is. Still to do (K0b): grouping of jump cuts (T11), covering printed captions (T9), outline goal sentences (T12), the sentence snap (T1).

**Not in K0/K1, by design:** `Command::SetChat` or any other way to put a chat log in the library: the media room or desk fills `Library::chat` as it fills `Library::speech`.

### Decisions by core: K2 (moves and poses) and K0b

All in `core/src/pose.rs` (pure: frame, item id, settings), used by `layers_at`. Tests: `core/tests/moves.rs`, `core/tests/k0b.rs`. Strips to look at: `cargo run -p editor-draw --example moves_check -- <folder>`.

- **`Move::speed`** (new, default 1, 0.25 to 4, refused outside) next to `strength` (0 to 3). Periods at speed 1: shake 0.5 s (12 jumps of 1/24 s, which snap, so it loops cleanly), bob 0.8 s, waddle 0.6 s (one full step), bounce 0.9 s (hop 80%, squash 20%), sweat 1.0 s, tears 0.9 s, steam 1.2 s. Spin makes whole turns, `round(speed * seconds / 1.2)` but at least one, eased, and is upright on its last frame (strength does not change it).
- **Ways in and out:** every move eases in over 6 frames at its start and out over 6 at its end (`pose::RAMP`), so the first and the last frame of a move are at rest. Moves are timed by their anchors (`from`, `until`, else the end of the item), so they follow the clip through cuts. Whole-thing ways in and out are still the item's `enter`/`leave`.
- **What goes where:** whole-body turn and squash are in `Pose` (the drawer turns them round the middle of the bounds); moving the whole body (shake jitter, bob, hop) is a shift of the layer's box, because `Pose` has no place of its own. Arms and legs swing by `PartPose::turn` (Line parts turn round their first end). A bob lifts `head`. Part and drop numbers are in the character's own units.
- **Drops:** sweat (1 to 4 drops, from both sides of the head, falling and fading), tears (one stream from each eye, two each from strength 1.5), steam (1 to 3 puffs rising and growing from the head top). Positions come from the figure's `Head` parts (or body) and its face; at most 12 drops; all inside -0.95 to 0.95 (tested for the four characters), because the drawer does not turn them with the body.
- **Pictures:** `What::Picture` with `moves` or `face` is moved as a layer (turn, squash, shift), and when it has a face or drops there is a second layer in front of it, `Paint::Decor { face, pose }` (`LayerKey::Decor(item)`), same box and turn. The drawer draws it as a `Figure` with no parts, this face and this pose (turn and squash already in the layer). Props: `moves` give the prop's layer a shift and its pose a turn and squash; whether `draw_prop` honours them is the drawer's.
- **Bubble:** `Paint::Bubble { kind, body, tip }` (`LayerKey::Bubble`): the layer's box is the whole picture including the tail, `body` is the words' box and `tip` the tail's end, both as parts of that picture, to hand to `draw_bubble`. The words (`LayerKey::BubbleText`) lie in the middle of the body, on no background. Size is estimated from the number of characters (words at most 0.38 of the frame wide, size 0.05), so preview and export agree without drawing the text first; the bubble sits above the character, leans toward the middle of the frame, and the tail ends on the head. Both are inside the frame.
- **Facing:** `flip` is only what the person (or Claude) sets; a walk does not turn the character round. Claude can send `flip` with a `walk` that goes left.
- **T1:** `words::snap_to_sentences(speech, from, to) -> Snapped { span, from_moved, to_moved }` moves a start back to its sentence start and an end forward to its sentence end (at quiet places, at most 80 words each way, never inwards; no words: unchanged).
- **T12:** `words::story_outline(speech, every) -> Vec<StoryLine>` with plan sentences, "how it went" sentences, laughs and long quiet (`AFK` = 60 s), as facts, not a ranking.
- **T9:** `Facts::words_band: Option<(top, bottom)>` (parts of the frame's height; the player fills it). `check()` warns (`Creative`) when a label, chat or character sits on it. It is a geometry rule only.
- **T11:** `check::grouped(&warnings) -> Vec<Group>` (kind, count, first message, range, clips, items).

**Bubble inside a cell (fix, core).** The bubble is no longer made on the full frame and then squeezed into the cell (that squashed it, because place is scaled by the cell's width and height separately). It is made inside the cell from where the character stands there, with every length (words size, padding, line width, tail) multiplied by the cell's width, so its proportions equal those outside a cell. It sits above the head; with no room above (a short cell) it goes beside the head, on the side with more room, and is kept inside the cell. Words are centred in the body, the tail ends on the head. Tests: `core/tests/bubble_in_cell.rs`.

## Animation

Founder's rule: animation is its own thing, with an Animations tab. Built in core (`core/src/animation.rs`, tests `core/tests/animation.rs`). A value changes over time by keyframes; both drawers see only boxes that change per frame (`layers_at_in` does it all), so no drawer needs to know.

**Model.**
- `Timeline::animations: Vec<Animation>`; `Animation { id: AnimationId (a5), target, property, keys, braces }`. One animation per (target, property).
- `Target::Item(ItemId)` or `Target::Clip(ClipId)`. `Property`: `Divide` (the dividing line of a split of exactly two cells, 0 to 1; the cell that is left has no width; the gap closes within 0.05 of an end; left/right or top/bottom by the split's layout), `CellX/CellY/CellWidth/CellHeight/CellRound(n)`, `CellCrop(n, Side)`, `PlaceX/PlaceY/Size/Turn/Opacity` (pictures, titles, characters, props, chat), `Crop(Side)` (a main clip, or a picture on top). `Divide` is worked out first, single cell numbers after it. `animation::fits` says what may go where; the commands refuse the rest (`cannot_animate`).
- `Keyframe { at: Anchor, value, ease }`: `at` is anchored like everything else (a moment of a clip, so keys follow cuts; cutting or splitting a clip re-points keys, and the moves, faces and bubble time of characters, to the piece that holds the moment), `ease` is how the value arrives from the key before. Keys are sorted by their frame when used; before the first and after the last the value holds.
- `AnimEase`: `Hold` (stays, jumps at the key), `Linear`, `Soft`, `Push` (fast, 3% overshoot: `back(1-(1-p)^2, 0.9)`; 0.2 gives 0.871), `Overshoot` (10%), and **`Resist`**: the founder's "a little bit of resistance". Strains for the first third, speeds up, is at the value at 70% of the time, gives a little more (4.5% at 85%) and settles back. `p` to value: 0.33 gives 0.108, 0.5 gives 0.364, 0.7 gives 1.000, 0.85 gives 1.045, 1.0 gives 1. Formula: `(p/0.7)^3` up to 0.7, then `1 + 0.045 sin(pi (p-0.7)/0.3)`. Meant for 0.35 to 0.6 s per push (the time between the two keys).
- Crops never leave less than 2% of the picture, whatever the value. Boxes may reach zero size; a cell with no width or height is not drawn, nor is anything inside it.

**Things in a cell** follow the cell's box as it changes, and scale with the cell's width (as before): squeezed into less room, a character keeps its shape and gets smaller, and when the cell has no width it shows nothing (decided: not clipped, squeezed; it is also cut by the cell's window). Bubbles inside a cell are made in the cell and move with it.

**The reaction (flinch and brace).**
- `MoveKind::Flinch` (+ `Move::angle`, degrees, 0 right, 90 down, 180 left, 270 up): a quick knock (0.3 own-units at strength 1, in the first fifth), settling back to rest on its last frame, 12 frames unless `until`. One `Move` for each time; works on characters, props and pictures.
- `MoveKind::Brace` and **`Animation::braces: Vec<Brace { item, strength, angle }>`**: the way to keep a reaction in step with a push. For each stretch between two keys where the value goes up (and the ease is not Hold), `layers_at` gives each braced item a Brace over exactly that stretch: for the first 70% it is squeezed up to 10% along the push toward its far edge (and eased a little away), then it springs past rest (stretched about 3%), recoils (0.22 units, 4 degrees of tip) and is at rest on the key's frame. It is made from the keys, so it follows when a key is moved. The braced item may be a character in the cell being pushed, or any other thing.

**Commands** (each one undo step, all in `Command`): `AddAnimation { timeline, target, property, keys, braces }` (the same target and property gets these keys instead and keeps its id; `Made::animations`), `SetKeyframes { animation, keys }` (all keys; none removes the animation), `RemoveKeyframes { animation, which: [index] }` (none left removes it), `SetBraces { animation, braces }`, `RemoveAnimation { animation }`. Taking away what is animated takes its animations (a note says so); `CopyTimeline` gives the copy its own. Review shows "Added/Changed/Removed an animation".
**Listing:** `animation::animations_of(t, layout, Target)` gives `AnimationInfo { id, target, property: "divide" | "cell 2 width" | "crop left" | ..., keys: [(frame, value, ease)] }` in time order; `Timeline::animation(id)`, `Timeline::animations_of(target)` give the stored ones.
**Check:** `Facts::face_box` (the face as a box of the source picture, filled by the player when it knows) lets `check()` warn (Creative) when an animated crop of a clip or a Main cell cuts the face at one of its keys. Nothing is said when it is not known.

**Worked example: the founder's scene** (also the data of `founders_scene()` in the tests). A split of the streamer (cell 1, Main) and a robot (cell 2, a panel, the robot a character inside it at 0.5, 0.7 across 0.6), the dividing line pushed on his four beats, half a second each. Beats on the timeline: "cars" f60, "Transformers" f120, "Robocops" f180, "I haven't seen shit" f240. Divide goes 0.5, 0.6, 0.7, 0.8, 1.0:
```
AddAnimation { target: Item(split), property: Divide, braces: [Brace { item: robot, strength: 1, angle: 0 }],
  keys: [ (f0, 0.5, Linear),
          (f60, 0.5, Linear),  (f75, 0.6, Resist),
          (f120, 0.6, Linear), (f135, 0.7, Resist),
          (f180, 0.7, Linear), (f195, 0.8, Resist),
          (f240, 0.8, Linear), (f255, 1.0, Resist) ] }
```
(each beat key is anchored to the word, `Anchor::Moment`; the arrival key 15 frames after it.) Numbers tested: the line is 0.5 on f59 and f60; 0.5108 on f65 (strain: 0.108 of the push); 0.6044 on f88 (the give: 4.4% past); exactly 0.6 on f75 and long after; the same for 0.7 and 0.8; the last push reaches 1.0 by f252 with the overshoot clamped, from f255 the right cell's box is x 1.0, width 0 and neither it nor the robot is drawn. Between pushes the robot sits at x = cell.x + 0.5 cell.width (0.805 at 0.6, 0.855 at 0.7, 0.905 at 0.8) with width 0.6 of the cell's; on f65 it is squeezed (stretch_x 0.989), at f70 about 0.91, at f73 sprung past rest (above 1.0) and tipped, and at rest on f75, f135, f195.

**For the bridge (Claude's functions).** Suggested: `t.animate("i40", {property:"divide", keys:[["cars", 0.6, "resist"], ["Transformers", 0.7, "resist"], ...], over:0.5, brace:"i41"})` where a word or time gives the start of each push and `over` its length (the arrival key is `over` seconds later; the key before it is the start, holding the old value); `ease` names `hold|linear|soft|push|overshoot|resist`; `brace` takes the thing(s) pushed (angle default 0 for a push to the right: left cell pushes right; give 180 for the other way). `t.animations("i40")` lists `animations_of`. Remove with `RemoveAnimation`/`RemoveKeyframes`. To find a yell: the words say it (and the loudness). Characters get `t.character(..., {moves:[{move:"flinch", at:"cars", angle:0}]})` as one `Move` per time.
**For the player.** Nothing new to draw. The page must not assume a layer's box and window stay the same while its paint stays the same: a `divide` animation changes `Layer::window`, `x`, `y`, `width` and `height` every frame (a canvas that copies a same-file cell must be resized and redrawn when the window or size changes, not only when the paint does). Characters change their `Pose` every frame during a brace as they already do in a shake.
**For the Animations tab.** Show `animations_of` for what is chosen: one row per property with its keys on a small time strip, each key draggable in time (changes `Keyframe::at`, keep its anchor kind) and in value, an ease menu per key (six names), add key at the playhead, delete key (`RemoveKeyframes`), a "Divide" slider row for a two-cell split that adds a key at the playhead when moved (`SetKeyframes` with the new list), and for each animation a list of braced things ("pushes: the robot" with strength and angle: `SetBraces`). Every edit sends one command (one undo step); the whole animation can be deleted. What Claude made is the same data, so it opens there.
