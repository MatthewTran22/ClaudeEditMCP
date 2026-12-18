# Bridge engineer: notes

I now own `crates/claude` (CREATIVE.md section 3; OWNERS.json to follow). Slice C0 done on branch `worktree-agent-a69e8ad49ed7d0b0e`.

## What is here
- `story.rs`: the three readings (`outline(m,{story:true})`, `skim`, `words()` plain text) and `story_from` / `story_text`, which turn `t.story({...})` into core's `Story` (set with `SetStory`, undoable; acts default to the longest video, or say `m`). `Session::story` in edits.rs.
- `edits/creative.rs` (C1): `t.crop`, `t.split({...})` (layouts left_right, top_bottom, pip, thirds, face_big, free; cell = `{}`, `{crop}`, `{media|file}`, `{colour}`, `box`, `fit`, `round`), `t.split("i40", {...})` to change, `in:"i40.1"` on `t.place` / `t.text` (`Item::inside`), `crop` on `t.place`. `t.split("c3", 12)` is still the clip split. Presets come from core's `SplitLayout::boxes`; `face_big` is TopBottom with the cropped face cam on top. Character and chat in a cell are refused as "not built yet" (C2/C3).
- `look(.., {grid:true})` is accepted and says the grid is not drawn yet: the drawing is the player's (`media/sheet.rs`).
- `outline(story)` asks for the words of the WHOLE file (the founder said yes), says the wait, never starts on import.
- Guides follow the founder's answers of 17 Dec, not CREATIVE.md: no fixed length (shorter than the recording, never over 2 h, Claude proposes one), real chat only (never invented), nothing the person imports is refused, a creative fill about every 30 s. `guide("creative")` is prefixed with "not built yet" (`help.rs NOT_YET`): remove it when C1 to C3 land.
- Tool fixes: T1 sentence snap (`edits.rs sentence_start/end`, `{exact:true}`), T2 trim, T3 text, T4 nearest, T5 `order:"recording"`/`before`, T6 `remove_edit`, T7 reads after `undo()` refused, T8 job lines, T11 one-line jump cuts + `t.hide_jumps()`, `stop()`, Cancelled, export default.

## Traps
- A new command goes in `prelude.js`, `commands.rs` and a search topic if it needs words. `execute.txt` is at 1,077 of 1,100 tokens.
- Answers print through `show`, so text is `key: value`, not JSON, in tests.
- Empty new edits are not saved by the desk, and `timeline("New")` reuses an empty edit: tests must add a clip.
- Whisper's model is missing in a worktree: `the_story_outline_asks_for_all_the_words_when_they_are_not_there` returns early there.
- Tests in `fix_tests.rs` use made-up words (`video()`), no ffmpeg.

## Left for later slices
C2/C3 (character, prop, animate, chat; chat only from the stream's real chat log). T9 (needs player's fact; the defaults and the check warning), T10 `scenes()`, `look {grid}`, `t.crop/split/character/chat/prop/animate`, Story tab. Player: output size "a most" in `media/export.rs` (I also lower it here by footage size), cancelled-not-failed in `export.rs`, `Job::seconds_left` for exports. Core: sentence snap helper and jump-cut grouping would replace my copies.
