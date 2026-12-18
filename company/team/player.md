# player

Owns how a video is taken in and made ready, and how it is drawn twice: crates/media (ffmpeg, sheets, preview copies, Whisper, export, render.rs) and engine import.rs, plus ui/player. Read company/IMPORT_SPEED.md and company/CREATIVE.md first.

## Built
- **Words on request**, **limits** (media/src/limits.rs: one Whisper per computer), parallel **sheets**, progress parts: see IMPORT_SPEED.md.
- **Page**: Play with an empty reel plays the recording; the probe never calls `editor()` after an `await`; a video that cannot show says why.
- **Creative drawing (P1)**: the crop is the part shown and fills its box, in both drawers (`object-view-box` in pure.rs `layer_css`; render.rs `place`). `Layer::window`/`round`: page wraps in `div.window` (scene.rs `sit_in_window`), export uses a tiny-skia mask. Colour fills its own box. Cells of one video share one decoder in the export (`Renderer::group`); the page uses one `<video>` per cell (the plan's fallback). Both call `layers_at_in`. `TextPicture` has `lead`, `one_line`, `round`.
- **Export (P0)**: `output_size(..., upscale)` is a most; `ExportOrder::upscale`; a stopped export is Cancelled; failures carry ffmpeg's last lines.
- **Sameness test**: `company/tests/sameness/` (README, run.mjs); project from `crates/media/tests/sameness.rs`.

- **Characters (P2)**: `editor_draw::draw_layer` (crates/draw/src/layer.rs) is the one call for `Paint::Figure/Prop/Bubble/Decor`; export: render.rs `figure_picture` + `place`; page: `Kind::Canvas` in scene.rs (`draw_canvas`, redraws only when the paint or size changed, `straight_rgba` before `putImageData`; a figure with a picture draws the picture first). The window wrapper's class is `cell-box`, NOT `window` (the app's own `.window` is grey).
- `MediaRoom::sheet_with_grid(shots, width, grid)` is the numbered 10x10 grid for look pictures. Chat names are bold. HD videos are read as BT.709 in the export (`hd_matrix`). `data-stage-ms` on the page's root says what drawing a moment costs; `perf.mjs` measures it.

## Watch for
- Worktrees that share a target folder can reuse each other's artifacts: after a merge, `touch crates/*/src/lib.rs`. Copy a built exe aside before running it.
- Tests that fail only in a worktree (missing untracked files): `sounds::every_sound_is_listed_and_exists`, `the_model_message_names_a_real_folder_without_dots`, `the_two_guides_are_the_words_of_the_plan`, four in media/tests/real.rs.
- Never restart dev engines without stopping their children; old builds start Whisper by themselves.
- A recording without a colour tag is BT.709 in Chrome and BT.601 in ffmpeg: colours differ.

## Open
- A speech bubble of a character inside a cell is drawn flat (core's bubble body/tip for `inside` items). One `<video>` plus canvas copies for same-file cells. `look(...,{grid:true})` in sheet.rs. Whisper work-ahead, Stop for words.
