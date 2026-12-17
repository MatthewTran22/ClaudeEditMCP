# Build report: slice by slice (integrator, 17 December)

Five engineers built SLICES.md in parallel: core and desk, the claude crate, media and engine, the page (ui/simple), and the bridge. I read the whole change against SLICES.md and ARCHITECTURE.md, fixed what I found, put it together and ran it. Numbers were taken once, on this computer, with the founder using it.

## What works, and how it was checked

- **Slices in core:** `AddSlices`, `ChangeSlice`, `MoveSlice` and `Insert` with a slice. A slice's clips stay together on Main. Dropping a slice switches its clips off, and keeping it again brings them back. Undo and redo work, and every change shows as a row.
- **Good means hands off:** checked once in `apply`, for every command by Claude. On the real stream, a label and a `t.remove` on a good slice were refused with `slice_is_good` and the way to open it again. A fade on its edge clip was allowed, as planned.
- **Claude's side:**
  - `guide("story")` and `guide("edit")` give the plan's texts word for word.
  - The new `t.*` slice calls work, and `t.check({slice})` gives everything heard in full.
  - `project()` gives the `watching:` and `next:` lines. Words not read yet are pointed out.
  - `t.show` puts the slice in front and waits for its preview. Nothing plays by itself.
- **Watching:** previews are 360p and kept by fingerprint in the cache. The engine serves `/preview/<key>`. The test browser runs with `--mute-audio`, and no page has `autoplay` (a test fails if one comes back).
- **The window:** the page engineer checked "Your video" in headless, muted Chrome. I did not look at it again.
- **Access instead of credits:** bridge protocol 2. There are `FREE_VIDEOS` and `MAX_COMPUTERS`, and old databases are moved over. The app now refuses with `no_access`.

**Tests:**
- App: `cargo test --workspace` gave 266 passed, 0 failed, 15 ignored. `editor-claude` gave 68 passed afterwards.
- Bridge: `cargo test --workspace` gave 57 passed.
- `cargo clippy --all-targets` is clean in both. `cargo fmt` was run only on our crates.

**A whole job through execute on the 2 h 31 min stream.** I used the release `editor-dev-claude.exe`, my own home and project, and ports 4361 and 4362. I copied in the seeded words.
1. **List:** `t.slices` listed 3 moments and answered "not read yet: ...".
2. **Keep and drop:** I kept 2 and dropped 1.
3. **Edit:** `t.add(m,{slice})` edited both, and `t.check({slice})` gave all words. I added a fade and a zoom.
4. **Show:** `t.show("s3")` came back ready. The preview was 640x360 and 18.37 s, with sound of the same length.
5. **Watching:** a `Watching` request made `project()` say `watching: s3 "the plane won't move", stopped at 0:12, on the words ...`.
6. **Good:** I marked both slices good, and changes by Claude were refused (see above).
7. **Order:** `t.order` moved the clips with their slices.
8. **Check:** `t.check()` warned about a stray end ("Everyone blow.") and a cut in the middle of sound.
9. **Export:** `t.export` finished in about 17 s, together with `t.show()`. The file is 1920x1080 from a 640x360 recording, 44.03 s, 1,321 frames, audio 44.03 s, -14.0 LUFS, LRA 3.6.

**Release:** `crates/desktop/release.ps1 -Out <scratch>/rel-slices` took 270 s, and 124 s again after the last change. The folder now also holds `editor-dev-claude.exe`, and `tools/` has `turbo.bin` and `ggml-cuda.dll`.

## What I changed while putting it together

- **Built twice:** the claude crate had its own sentence-edge and printed-words checks and its own slice names on warnings. These were also in core, so every warning came twice. I removed the claude copies, because the rules are core's. `t.add` no longer sends a second command to make a slice a draft: core's `Insert` already does that.
- **The export is 1080p by default.** `t.export({size:"source"})` keeps the recording's size, and an unknown size is refused.
- **The permit knows the edit:**
  - `Permit::ask` now gets `{name, edit}`. `edit` is `door::edit_fingerprint`: a stable hash of what the video is made of, with no names or ids.
  - A renamed copy is therefore no longer a new free video. A test covers this.
  - The refusal is `no_access`, and the comments about credits are reworded.
- **A stale "watching":** after a slice moved, `project()` named the words of another slice. Now it says where the person stopped is not known, until the page says again. The test fails without this.
- **Clippy:** I fixed the warnings in core, media and the bridge, and two doc comments the claude crate had split.

## Still broken or not done

- **Fresh Claude:** nobody has run the pass test with a fresh Claude, and nobody has run real Whisper on a fresh project. The model and the GPU DLL are now in `editor/tools`.
- **Good slices:** Claude can still change timeline settings (shape, captions, volume) while slices are good. Those change good slices too.
- **Printed words:** the check guesses that they sit in the bottom fifth of the picture. `words_on_picture` is only yes or no.
- **Warning times:** `t.check({slice})` gives them in time on the whole edit, not in time within the slice.
- **The page:**
  - Nobody saw it in the Tauri window this round.
  - The big shell page was not rebuilt.
  - The engine was never shown to receive the `Watching` requests the page sends.
- **Refusals that cannot be stopped:** a changed app, a new account for each free video, or a bridge clock set back (see bridge/README.md). `bridge/helper` still sends the video name as the edit, but it is only for testing the server.
- **Older open items:** the window cannot say "speech is slow", there is no cap on project size, an unreadable file is found only at export, and the tray has never been clicked.

## Start the release build with its own home, project and ports

```powershell
$R = "C:\Users\yourl\AppData\Local\Temp\claude\s\298755144717\scratchpad\rel-slices"
$J = "C:\Users\yourl\AppData\Local\Temp\claude\s\298755144717\scratchpad\slices\job"
$env:EDITOR_CLAUDE_PORT = "4362"
& "$R\editor-dev-claude.exe" --home "$J\home" --project "$J\proj" --port 4361 --web "$R\web"
# then: & "$R\editor-do.exe" --home "$J\home" run script.js     page: http://127.0.0.1:4361/simple/?key=dev
```
