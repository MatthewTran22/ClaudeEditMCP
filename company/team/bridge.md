# Bridge engineer: notes

I now own `crates/claude` (CREATIVE.md section 3; OWNERS.json to follow). Slice C0 done on branch `worktree-agent-a69e8ad49ed7d0b0e`.

## What is here
- `story.rs`: the three readings (`outline(m,{story:true})`, `skim`, `words()` plain text) and `story_from` / `story_text`, which turn `t.story({...})` into core's `Story` (set with `SetStory`, undoable; acts default to the longest video, or say `m`). `Session::story` in edits.rs.
- `edits/creative.rs` (C1): `t.crop`, `t.split({...})` (layouts left_right, top_bottom, pip, thirds, face_big, free; cell = `{}`, `{crop}`, `{media|file}`, `{colour}`, `box`, `fit`, `round`), `t.split("i40", {...})` to change, `in:"i40.1"` on `t.place` / `t.text` (`Item::inside`), `crop` on `t.place`. `t.split("c3", 12)` is still the clip split. Presets come from core's `SplitLayout::boxes`; `face_big` is TopBottom with the cropped face cam on top. Character and chat in a cell are refused as "not built yet" (C2/C3).
- `edits/characters.rs` (C2): `character({name, like|parts|picture, colour, eyes, ...})`, `characters()`, `remove_character`, `t.character({who, at, until, x, y, size, face, faces, moves, strength, walk|path, says, in})`, `t.prop`, `t.animate("i12", ...)` (also a picture the person brought). `who` is a name, `f1`, a starting one (made on first use) or `m5` (a file). A cell may say `right:{character:{...}}`. Chat is the only thing refused as not built (C3: only from the stream's real chat).
- `look(.., {grid:true})` is accepted and says the grid is not drawn yet: the drawing is the player's (`media/sheet.rs`).
- `outline(story)` asks for the words of the WHOLE file (the founder said yes), says the wait, never starts on import.
- Guides follow the founder's answers of 17 Dec, not CREATIVE.md: no fixed length (shorter than the recording, never over 2 h, Claude proposes one), real chat only (never invented), nothing the person imports is refused, a creative fill about every 30 s. `guide("creative")` is prefixed with "not built yet" (`help.rs NOT_YET`): remove it when C1 to C3 land.
- Tool fixes: T1 sentence snap (`edits.rs sentence_start/end`, `{exact:true}`), T2 trim, T3 text, T4 nearest, T5 `order:"recording"`/`before`, T6 `remove_edit`, T7 reads after `undo()` refused, T8 job lines, T11 one-line jump cuts + `t.hide_jumps()`, `stop()`, Cancelled, export default.

## Traps
- A new command goes in `prelude.js`, `commands.rs` and a search topic if it needs words. `execute.txt` is at 1,077 of 1,100 tokens.
- Answers print through `show`, so text is `key: value`, not JSON, in tests.
- Empty new edits are not saved by the desk, and `timeline("New")` reuses an empty edit: tests must add a clip.
- Whisper's model is missing in a worktree: `the_story_outline_asks_for_all_the_words_when_they_are_not_there` returns early there.
- Tests in `fix_tests.rs`, `creative_tests.rs`, `character_tests.rs` use made-up words (`video()`), no ffmpeg.
- A shared build dir can serve a stale `editor_messages` from another worktree: if a struct "misses a field" that is not in the source, touch the crate's file and rebuild.
- A search entry over 1,600 chars is dropped by `help::search`: keep each command text short.

## Left for later slices
C3 (`t.chat`, only from the stream's real chat log). Player: moves, drops and the bubble tail are drawn by core K2 and the drawer; until then a character is data and a resting pose. T9 (needs player's fact; the defaults and the check warning), T10 `scenes()`, `look {grid}`, `t.crop/split/character/chat/prop/animate`, Story tab. Player: output size "a most" in `media/export.rs` (I also lower it here by footage size), cancelled-not-failed in `export.rs`, `Job::seconds_left` for exports. Core: sentence snap helper and jump-cut grouping would replace my copies.

## One edit, loudness, notes for core (17 Dec, later)
- `timeline()` gives the project's one edit (`Session::the_edit`: the one with the newest clip or thing). A new name is refused unless the edit is blank (then it is renamed, first call). Older edits: `project()` lists them, only `remove_edit` works on them. Every changing script ends by saying what the person sees.
- `t.check()`: `heard` only for up to 12 pieces, `{warnings_only:true}`. `t.crop(undefined, box, {from, until})` splits the clip first. `t.animate(id, {says:false})` removes a bubble. `t.remove(split)` removes what stands in it unless `{keep_inside:true}`.
- `loud(m, from, to, {most})` (`loud.rs`) reads `Speech::loudness`; `words(.., {each_word:true})`.
- For core: (1) the creative warning "N splits, characters or chats start within 0 seconds" fires for a split and its own character: skip things inside the split. (2) A bubble's size follows the character's size: let it follow its text, with a cap.
- Ready for the Animation section (keys over time on cells, divide, place, crops).

## Animation (17 Dec)
- `edits/animation.rs`: `t.animate(id, {property, keys, over, from, brace, ease})` (properties: divide, cellN.x/y/width/height/round/crop_*, x y size turn opacity, crop_*; N is 0-based like "i40.1"), `t.push(split, {beats})`, `t.animations(id)`, `keys:false` or `t.remove("a5")`, `moves:["flinch"]` with `at:[..]`, `away`. `t.animate` with `property` is an animation, without it moves/face/says. The edit is the LAST in the list (as the screen shows it).
- `animation_tests.rs` has the founder's scene end to end; `guide("creative")` has the same script.
- `tests::one_script_cannot_make_thousands_of_edits_or_changes` is close to its 5 s limit on a busy PC (passes alone).
