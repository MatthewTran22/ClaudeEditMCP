# Build report: the testers' bugs, last round (integrator, 17 December)

Two testers, one by hand and one with Claude, sent 19 bugs. Each was made to happen on a copy of the stream project, fixed at its cause, and given a test where one can catch it. The earlier report is in git history.

Release folder: `C:\Users\yourl\AppData\Local\Temp\claude\s\298755144717\scratchpad\rel-editor` (fresh). Pictures of the five mock states, and 1100x700: `...\scratchpad\editor\final`. Checked in headless, muted Edge; no sound was played.

## Fixed

- **Space, J, K, L** now play, pause and shuttle (J/L double the speed, K stops). Space never presses the button that has the focus, so a focused Effects tile no longer adds a stray effect. Checked: Space played 1.4 s, L L ran at 2x, J went back.
- **Ctrl+Z, Ctrl+Shift+Z / Ctrl+Y, Ctrl+E** work in the full editor (top bar).
- **Zoom jumped** after undo or adding to the reel: zoomed in, the raw footage was still squeezed, so the seconds in view changed with the reel. Now closer than Fit both are at the same scale (REEL.md), and a zoom keeps the moment under the mouse. This also fixes the uneven ruler over the raw part.
- **"Getting videoplayback.mp4 ready, 50%" forever**: asking for a sheet of small pictures past the end made all of them again, deleting them first. That was also the black thumbnail and the gaps.
- **Words failed on a music .wav**: a sound file now says "No words" quietly; the reason and how to try again are on hover.
- **Effects** have their name ("Slow push in 1.25x") on the lane and in Details, with Amount, Comes in, Goes out or Strength. Short texts and effects are named beside them, as in the mock.
- **Pictures on Overlay** show their small picture; Details has Size, Across, Down, Turn, See-through.
- **Export window**: This edit / All edits, the full folder path, length at the foot, darker shade, and it stays open to show progress and "ready" with Show in folder.
- **t.good** now keeps what Claude did, so only the newest clips stay marked.
- **leave_out** cuts lines with nothing said between them as one: the testers' case gives 2 pieces, no empty ones.
- **t.add**: "maybe $500" finds "maybe$500"; an end found far away gets a warning.
- **Raw label 2:31:10** now 2:31:09. **project() said the window was closed** while a browser page listened. An empty edit's ruler counts across a minute.

## Not bugs

- First clip named by its file: the mock does the same.
- Clicking a clip does not move the playhead: UX.md 7.3 says it stays.

## Still different from the mock, or left

- Text added from the Text tab or by Claude is thin, with an outline but no shadow; the mock's is bold. Changing the look touches export, so it waits.
- No expected file size: the encoder picks its own rate, so a number would be a guess.
- At 1100x700, with the stretches line, the lowest lane needs a scroll.
- Picture position is two sliders, not the mock's X and Y fields; no Movement section.
- No test for the folder made absolute (a relative folder in a test would land in the source tree).

Tests: `cargo test --workspace` 386 passed, 0 failed, 15 ignored. Clippy clean natively and for wasm.
