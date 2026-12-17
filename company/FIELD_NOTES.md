# Field notes: a 4-minute highlights video made from a 2 h 31 min stream

The rough editor only found words and showed stills. The video was made outside it with ffmpeg and Python. Each need applies by hand and through Claude. Worst first.

1. **No video made of many moments.** make_clip gives one clip with parts left out. Ours has 16, not in stream order.
   *Needs:* a timeline. By hand: drag, trim, reorder. Claude: add, move, trim and remove a piece by its ID.

2. **Word times are wrong or too coarse.** read_words gives whole seconds. Stored times were up to 3 s off near pauses: "Captain" is listed at 2964.5 and heard at 2967.6. "Not a single one" was 2 s off, so the planned cut lost the joke.
   *Needs:* times checked against the sound, a waveform, and cuts to one frame. Claude gets start and end in hundredths of a second.

3. **Claude cannot check a finished cut.** We transcribed the export ourselves to prove no word was lost.
   *Needs:* after each edit, a transcript of the result, loudness, and pictures at every join. By hand: instant playback from any point.

4. **Burnt-in captions ruin cuts.** The stream's captions pile up, so the viewer read "speeches are hard" over a different joke. We wrote a filter that paints them out, then added our own. It leaves a smear.
   *Needs:* find burnt-in text, hide it, and add captions from corrected words. Warn when on-screen words differ from speech.

5. **No zoom, pan, shake, spin, freeze, black or black-and-white.** The handbrake joke needs silence, then a fast zoom on "Wait".
   *Needs:* zoom to a face or a drawn box, with easing. Claude: "zoom to the face at this word". Warn above about 1.7x on small video, where it goes soft.

6. **Pop-ups hide the subject.** A donation card covered the frog hat for the whole "He soared too high" punchline. We swapped in an earlier picture.
   *Needs:* warn when something covers the face. Allow different picture over the same sound.

7. **No sound effects or level control.** The first funeral music and alarm were drowned out, and two stamps covered words.
   *Needs:* a licensed sound library, snapping a sound's hit to a word or frame, automatic lowering of the stream, and a warning when an effect is hidden or covers speech.

8. **Jump cuts in the same framing.** Seven looked like mistakes. We alternated wide and about 1.25x.
   *Needs:* flag them and offer a one-click reframe.

9. **No text or labels.** One label was up for 1.2 s and partly lost in a transition.
   *Needs:* animated labels that avoid faces, captions and chat. Warn under 1.5 s.

10. **No loudness matching.** The opening, Evil's scene and the ending were 12 to 18 dB quieter in the background.
    *Needs:* match clips, add tiny fades at joins, finish at -14 LUFS without clipping.

11. **Names and speakers are unreliable.** Vedal became "Vidal", "V-Duel" and "Beetle". Viewer messages, Neuro and Evil run together.
    *Needs:* a names list that corrects the whole transcript, and speaker labels.

12. **Finding moments costs too much.** Reading the stream took six calls and a lot of text.
    *Needs:* a short list of likely moments, with time, quote and reason.

13. **Rebuilding is slow.** A full render took 7 to 10 minutes on a busy machine. One caption change re-rendered its whole moment.
    *Needs:* live preview, re-rendering only changed seconds, and undo for every step, including Claude's.

**Unsolved:** music cannot be separated from voice, so it can jump at cuts. Nobody has listened to the result yet.

## The founder's verdict on the finished video
"Pretty good", and it performs well. Some of the card pop-ups felt unnecessary. So: labels and cards only when the joke needs them, fewer by default, and each one quick to remove by hand or by asking.

## From the first real run of the app (17 December), worst first
1. **The outline does not help choosing.** It gives word counts and two "fun" flags, so Claude read about 15 of 151 minutes and missed the best jokes. *Needs:* for each stretch, what is talked about in the speaker's own words, cheap enough to cover the whole video, and a clear nudge to read all of it, or at least to say what was not read.
2. **The ending was cut off** ("What are the steps to get us out of a stall again? Chat."). *Needs:* check() warns when the first or last line is not a whole sentence.
3. **Dead lines stayed in** ("Filtered", a side topic inside the funeral). *Needs:* the full heard text back by default before export, with a question: is every line needed?
4. Exports are 640x360, the size of the source. *Needs:* 1080p by default, so text and zooms are sharp.
5. "i24 would have run past the end" did not say what i24 was. Use names.
6. Reframing cropped the stream's own captions and check() said nothing.

## Found by the founder, 17 December
Claude used the real app through MCP on a 2.5 hour stream with one overlay picture whose file was missing. Each of these is now a permanent test in `app/crates/claude/src/tools_tests.rs`.

1. **Looking at the finished edit failed when any file was missing.** `t.look('0:30')` answered with a fixed list of moments (it ignored the time) and then raw ffmpeg text and no pictures. Now the frame is made without the missing thing, and one line names it by item id and name and says the person must find it again in the editor. `t.look("0:30")`, `t.look(["0:30","1:10"])`, `t.look({at})` and `look(t, times)` give the edit at those times, zooms drawn. Tests: `looking_at_the_edit_works_when_an_overlay_picture_is_missing`, `looking_at_a_time_gives_that_time_with_the_zoom_drawn`.
2. **A folder path and raw tool text reached Claude.** Cleaned where answers and script errors leave (`clean.rs`, used by `sandbox.rs` and `door.rs`), not for this one case. Test: `no_folder_and_no_program_text_reaches_claude`.
3. **Search found nothing for "look".** Every command of the sandbox now has an entry (`commands.rs`) with arguments and an example. Test: `every_command_of_the_sandbox_is_found_by_its_name`, which asks the sandbox for its own list.
4. **Nothing said how to open an edit.** Now in the description of execute, in project(), in search ("edit", "open", "timeline"), and an unknown name such as `edit` is answered with the nearest command. Test: `how_to_open_an_edit_is_in_the_description_project_search_and_the_error`.

Small ones on the way: a zoom in `t.items()` shows its aim (`a_zoom_in_the_list_of_things_shows_its_aim`); raw footage the person deleted in the editor shows in project() and history() (`raw_footage_the_person_deleted_is_described_in_project_and_history`).
