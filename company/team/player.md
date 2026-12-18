# player

Owns how a video is taken in and made ready, and how it is drawn twice: crates/media (ffmpeg, sheets, preview copies, Whisper, export, render.rs) and engine import.rs, plus ui/player. Read company/IMPORT_SPEED.md and company/CREATIVE.md first.

## Built
- **Words on request** (hear.rs, work.rs `WordsAsk`): import starts no Whisper; asks make only their stretch; `Speech::covers`; `check()` warns `NoWords`; Words tab "Get the words".
- **Limits** (media/src/limits.rs): one Whisper per computer (lock file), sheet ffmpegs by free memory and cores, below-normal priority; page caches bounded.
- **Sheets** in parallel ranges (`thumb_ranges`); progress parts with counts and time left (`parts()`).
- **Page**: Play with an empty reel plays the recording; the probe never calls `editor()` after an `await`; a video that cannot show says why.
- **Creative drawing (P1)**: the crop is the part shown and fills its box, in both drawers (`object-view-box` in pure.rs `layer_css`; render.rs `place`). `Layer::window`/`round`: page wraps in `div.window` (scene.rs `sit_in_window`), export uses a tiny-skia mask. Colour fills its own box. Cells of one video share one decoder in the export (`Renderer::group`); the page uses one `<video>` per cell (the plan's fallback). Both call `layers_at_in`. `TextPicture` has `lead`, `one_line`, `round`.
- **Export (P0)**: `output_size(..., upscale)` is a most; `ExportOrder::upscale`; a stopped export is Cancelled; failures carry ffmpeg's last lines.
- **Sameness test**: `company/tests/sameness/` (README, run.mjs); project from `crates/media/tests/sameness.rs`.

## Watch for
- Worktrees that share a target folder can reuse each other's artifacts: after a merge, `touch crates/*/src/lib.rs`. Copy a built exe aside before running it.
- Tests that fail only in a worktree (missing untracked files): `sounds::every_sound_is_listed_and_exists`, `the_model_message_names_a_real_folder_without_dots`, `the_two_guides_are_the_words_of_the_plan`, four in media/tests/real.rs.
- Never restart dev engines without stopping their children; old builds start Whisper by themselves.
- A recording without a colour tag is BT.709 in Chrome and BT.601 in ffmpeg: colours differ.

## Open
- P2: `Paint::Figure`/`Prop` in render.rs and a `<canvas>` entry in scene.rs (needs crates/draw). One `<video>` plus canvas copies for same-file cells. `look(...,{grid:true})` in sheet.rs. Whisper work-ahead, Stop for words.
