# Core engineer (Claude's tools): notes

## Layout (`app/crates/claude/src`)
- `door.rs`: the one place scripts run and answers leave. `sandbox.rs`: QuickJS; `prelude.js` builds the commands. `host.rs` (globals), `edits.rs` (`t.*`), `slices.rs` (slices, `t.look`), `reel.rs` (raw footage), `help.rs` (search topics, guides), `execute.txt` (the tool description; the test caps it at bytes/4 <= 1,100, about 20 bytes left), `commands.rs` (every command with arguments and an example; search answers from it).
- `clean.rs`: what may reach Claude. `for_claude` cleans one failure (program text becomes one plain sentence, places are cut); `answer_for_claude` is the net over every answer. Sandbox errors and door failures pass through it.
- `tools_tests.rs`: the founder's four scenarios of 17 December (FIELD_NOTES.md).

## Rules and traps
- A new command goes in `prelude.js` AND `commands.rs`. The test `every_command_of_the_sandbox_is_found_by_its_name` runs the sandbox, reads its real names and fails if search or the table misses one, or has a stale one. Engine globals (`console`, `performance`) are listed in that test.
- `t.look(times)` draws the edit as exported, zoom included. Missing files are left out (`media/sheet.rs`, `Renderer::draw_without_unreadable`) and named in one line pushed to `session.log`, so it shows even if the script does not return it. Exports still refuse missing files.
- `without_paths` (host.rs) cuts from the first slash-like thing to the end. Never run it over code or words a person or recording wrote; script errors only get the net.
- Never tell Claude a path. Test with a folder name and assert it is absent.
- project() ends its edit list with `open an edit: t = timeline("t1")`. An unknown global names the nearest command (`commands::nearest`, hand-written `ALIASES` plus spelling distance).
- No Claude command for `RemoveRaw`, by design. If the person deleted raw footage, project() shows the smaller raw text, or `raw: none left` once a stretch exists; history() shows the step as Person with the editor's title.
- Files are CRLF in git. Format single files with `rustfmt --edition 2024 file`, never `cargo fmt --all`. `COMMANDS` is `#[rustfmt::skip]`.

## Fails only in a worktree (git-ignored tools missing)
`slice_tests::the_two_guides_are_the_words_of_the_plan`; media `sounds::every_sound_is_listed_and_exists`, `faults::the_model_message_names_a_real_folder_without_dots`, four in `tests/real.rs`.

## Open
- Tried only by unit tests (real ffmpeg pictures), not through the running app.
- Several times make one sheet (at most 12); cells are told apart by the label written on them.
- door.rs and host.rs belong to another engineer now: my edits there are a few lines.

## Creative types (K0, K1: done 17 Dec; see CREATIVE.md "Decisions by core")
- New files: `core/src/creative.rs` (all new types), `split.rs` (box and crop maths: `size_in_box`, `state`, `cells_at`), `chat.rs` (lines as layers), `figure.rs` (built-in characters), `apply/creative.rs` (checks, figures, story, freeing things inside a split). Tests: `core/tests/creative.rs`; `tests/old_project.json` is a project saved before all this (rewrite it with `cargo test -p editor-core --test creative -- --ignored make_the_old_project_file`).
- Rule: the cropped part fills its box (`Layer::crop` = shown part, box has its shape, `window` cuts it). A new field on `Item`, `Clip`, `What::Picture`, `Paint::Text`, `Layer` means every struct literal in other crates needs it: `inside: None`, `crop`, `moves/path/face`, `window/round`.
- Chat log: `Library::chat`; call `layers_at_in` with the library to see it.
- K2 done (18 Dec): `core/src/pose.rs` (`pose_at`, `TimedMove`), moves in `tests/moves.rs`; look at `cargo run -p editor-draw --example moves_check -- <folder>`. K0b done: `words::snap_to_sentences`, `words::story_outline`, `Facts::words_band` + warning, `check::grouped` (tests/k0b.rs). Player needs: draw `Paint::Bubble`, `Paint::Decor`, windows; P3 must read 8-digit colours and the `lead` word. Moves are periodic with exact numbers: change a period and `tests/moves.rs` says so.
- Animation (18 Dec): `core/src/animation.rs`; keyframes on split cells, clip crop, place; ease `Resist`; `Animation::braces` + `MoveKind::Brace`/`Flinch`; commands AddAnimation, SetKeyframes, RemoveKeyframes, SetBraces, RemoveAnimation. Design and the founder's scene in CREATIVE.md "Animation"; tests `tests/animation.rs`. Cutting or splitting a clip re-points animation keys and character move/face/bubble anchors (`rehome` in `apply/main_lane.rs`). Adding a field to `Move` or `TimedMove` means patching literals in `crates/claude` and `draw/examples`.
