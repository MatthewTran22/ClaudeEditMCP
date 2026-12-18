# Sameness: crop and split screen, preview against export

Run before every merge that touches `ui/player`, `crates/media/src/render.rs` or `crates/core/src/layers.rs`:

```
# build the page (trunk build --offline --dist <folder>) and the engine (cargo build -p editor-claude --bin editor-dev-claude)
node company/tests/sameness/run.mjs --engine <editor-dev-claude.exe> --web <page folder> --out <work folder> [--port 4444]
```
Headless, muted, nothing visible; ports `--port` and `--port + 1`; everything it starts it stops. Copy the engine exe first when other builds share the target folder.

It makes a 10 s test pattern (colour bars with a grid, tagged BT.709) and a second tinted copy, a project with a crop and six split screens (thirds over a crop, left/right, top/bottom with two files, picture in picture of one video twice, a slide half way, round corners), really exports each frame (a few frames of it), and takes a picture of the page's stage at the same frame (1280x720). It compares them and writes `report.md` plus `<frame>.export.png`, `.preview.png` and `.diff.png` (differences times 4).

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

**Colour:** a recording that is not tagged with its colour matrix is read by Chrome as BT.709 (it is HD) and by ffmpeg as BT.601: the colours then differ by up to 20/255 between page and export. Real recordings (Twitch, OBS) are tagged; the test pattern is too. Not fixed.
