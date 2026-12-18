# Sameness: crop and split screen, preview against export

Run before every merge that touches `ui/player`, `crates/media/src/render.rs` or `crates/core/src/layers.rs`:

```
# build the page (trunk build --offline --dist <folder>) and the engine (cargo build -p editor-claude --bin editor-dev-claude)
node company/tests/sameness/run.mjs --engine <editor-dev-claude.exe> --web <page folder> --out <work folder> [--port 4444]
```
Headless, muted, nothing visible; ports `--port` and `--port + 1`; everything it starts it stops. Copy the engine exe first when other builds share the target folder.

It makes a 10 s test pattern (colour bars with a grid, tagged BT.709) and a second tinted copy, a project with a crop and six split screens (thirds over a crop, left/right, top/bottom with two files, picture in picture of one video twice, a slide half way, round corners), and slice P2's things: a character at rest, shaking and sweating, a walk half way, a prop, a speech bubble, a face on a picture, the founder's scene (six frames in a row) and four characters at once, really exports each frame (a few frames of it), and takes a picture of the page's stage at the same frame (1280x720). It compares them and writes `report.md` plus `<frame>.export.png`, `.preview.png` and `.diff.png` (differences times 4).

**Tolerance:** at most 6% of the pixels differ by more than 32/255 in any colour, and the mean difference is under 6/255. This is looser than the plan's "2 px, 6/255" because the test pattern is made of 2 px white lines: a half-pixel difference in how the page and the export enlarge a picture moves a line by 1 px, and every line pixel counts.

**Results, 18 December 2026, debug build, my branch `player-p1`:**

| frame | second | pixels off | mean |
|---|---|---|---|
| crop (a quarter of the picture fills the frame, enlarged 2x) | 1.0 | 5.29% | 5.51 |
| thirds over a crop (cell crop counted on what the clip shows) | 1.5 | 2.43% | 3.07 |
| left/right, cropped main + colour | 3.0 | 1.32% | 2.31 |
| top/bottom, main + another file | 4.5 | 2.89% | 3.68 |
| picture in picture, one video twice | 6.0 | 2.30% | 2.95 |
| slide, half way in | 7.5 | 2.42% | 3.02 |
| round corners | 9.5 | 0.93% | 1.74 |

All pass. Where they differ: on the crop frame the export's picture lies 1 px to the right and about 1 px lower than the page's (measured on the grid lines: x 65.5 against 64.5), which is half a source pixel at 2x enlargement; the edges of the colour bars also differ in colour by a pixel (chroma). Cell edges and round corners are exact (grid lines at the same pixel).

**Colour:** a video of 720 lines or more that is not tagged with its colour matrix is read as BT.709 by Chrome and as BT.601 by ffmpeg, which made the export's colours differ by up to 20/255. The export now reads such videos as BT.709 too (`hd_matrix` in render.rs; it sets BT.709 for every video of 720 lines or more, so a rare HD file tagged BT.601 is read wrongly there). Measured with an untagged test pattern (`SAMENESS_UNTAGGED=1`): crop mean 10.2 to 5.0, left/right 3.4 to 2.0, top/bottom 6.5 to 3.3.

**Slice P2 (characters, props, bubbles, a face on a picture), 18 December 2026, same build:**

| frame | second | pixels off | mean |
|---|---|---|---|
| character at rest | 11.0 | 2.04% | 2.54 |
| shaking and sweating | 12.5 | 2.15% | 2.57 |
| walk half way | 15.0 | 1.96% | 2.49 |
| prop | 17.0 | 1.72% | 2.28 |
| speech bubble | 18.4 | 2.36% | 2.78 |
| face on a picture | 20.0 | 2.41% | 2.51 |
| founder's scene, 6 frames in a row | 23.0 to 23.17 | 0.86% to 1.14% | 1.79 to 2.06 |
| four characters at once | 27.5 | 3.11% | 3.24 |

The same drawer (`editor_draw::draw_layer`) draws every one, natively in the export and as wasm in the page, so the differences are only in how the picture is placed and scaled. With `--scenes <folder>` the harness also writes `founders-scene.png` (page left, export right) and `scene-strip.png` (six frames in a row, page on top, export below).

**Speed of the page** (`perf.mjs`; headless Chrome without a graphics card; a page built with opt-level 2, because the debug page is several times slower): while four characters shake, sweat, bounce, bob, cry and walk, the page held 60 frames a second (149 frames in 2.5 s, none longer than 20 ms, 95th percentile 16.8 ms). The page's own drawing took 1.0 ms on average with 7.7 ms worst when the characters start, 4 ms on average once all four redraw every frame, and 6.6 ms at the worst moment of the crowd (the plan's budget was 6 ms). The unoptimised debug page: 38 frames a second, 54 frames over 20 ms, 16 to 31 ms of drawing a moment.
