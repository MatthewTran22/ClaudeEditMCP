# player

Owns how a video is taken in and made ready: crates/media (ffmpeg, ffprobe, sheets, sound shapes, preview copies, Whisper) and crates/engine/src/import.rs. Read company/IMPORT_SPEED.md first: it has the measured times for the 8 h 35 min VOD.

## What I built (branch player-import, 17 Dec)
- **Words only on request.** Import starts no Whisper. `Shared.state.words_asks` is a list of asks (`WordsAsk`: file, from, to), newest first. `hear.rs pick_words` only listens inside an ask (`next_part_in`: first part a minute, then 300 s parts, never past the ask, 2 s overlap each side kept by `hear_part`). `MediaRoom::ask_words` (page: `Request::GetWords`, Claude: `need_words`, `wait_for_words`) adds an ask. `write_down_words` is "listen again from the start" and asks for the whole file.
- Coverage helpers on `Speech` (core/library.rs): `covers`, `heard_within`, `heard_stretches`. A `finished` speech covers everything, so projects from before keep working.
- `MediaStatus.words_heard`, `WordsStatus::Partial`, `check()` warning `WarningKind::NoWords`, Words tab "Words not made yet" with "Get the words" / "Get all the words", export window line when captions are on and words are missing.
- Claude: `find`, `fix_words`, `t.add` by words use the words that exist and say which stretches have none (`words_note`); `words(m, from, to)` asks for exactly that stretch and says "Getting the words ... N%, about S s left. Call again." The ask stays after the call ends.
- **Sheets in 6 parallel ranges** (`thumb_ranges`, `thumbs_range`), numbered over the file, one ffmpeg thread each.
- **Progress:** `parts()` gives each part (sound, pictures, preview copy) its own fraction, counts ("140 of 309 sheets") and time left; the ticker refreshes running work once a second.

## Limits (branch player-play)
- `crates/media/src/limits.rs`: one Whisper on the whole computer (lock file in temp, exclusive open), sheet ffmpeg count from free memory and cores (`EDITOR_MEMORY_MB` overrides). Whisper runs below normal priority and reads only its part of the audio.
- Page: `Play` with an empty reel plays the recording; the probe must never call `editor()` after an `await`; sheet and wave caches in the timeline are bounded.
- Never restart dev engines on a project with a file in it without killing their children: old builds start Whisper by themselves.

## Watch for
- A part of the file with no `done` marker: the page shows sheets as they appear; only `done` makes pictures 100%.
- `seconds_left` for Words comes from `words_speed` (audio seconds per wall second of the last part): None until the first part is done.
- Tests that need `sounds/`, the speech model or `bed_light_ragtime.wav` fail inside a worktree (untracked files, relative paths). They are not related to words: `sounds::every_sound_is_listed`, `the_model_message_names_a_real_folder`, `the_two_guides_are_the_words_of_the_plan`, four tests in media/tests/real.rs.
- Asks are not saved: after a restart nothing carries on by itself (the founder's rule). The words already made stay.

## Open
- No work-ahead setting (founder has not decided). A "Stop" for a words ask. Asking for the chosen stretch from the timeline (only "this edit" and "whole file" exist). Hardware decode for sheets is untried. Whisper flags for RTX are untried.
