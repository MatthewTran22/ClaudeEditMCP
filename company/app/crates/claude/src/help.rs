//! `search`: short help, read only. At most three entries, under 400 tokens.

pub const EXECUTE: &str = include_str!("execute.txt");
const STORY: &str = include_str!("guide_story.txt");
const EDIT: &str = include_str!("guide_edit.txt");
const CREATIVE: &str = include_str!("guide_creative.txt");
/// Said first in guide("creative") until the split, character and chat commands are merged (slices C1 to C3):
/// remove this line then.
const NOT_YET: &str = "Not built yet in this version: t.chat (a chat in a cell is refused; chat is the stream's real chat only). Crop, split, characters, props and t.animate exist. Use only commands that search finds.\n";

/// `guide("story")` and `guide("edit")`: the know-how of the two jobs, written once, here.
pub fn guide(topic: &serde_json::Value) -> Result<serde_json::Value, editor_core::Refused> {
    match topic.as_str().map(str::trim) {
        Some("story") => Ok(STORY.into()),
        Some("edit") => Ok(EDIT.into()),
        Some("creative") => Ok(format!("{NOT_YET}{CREATIVE}").into()),
        _ => Err(editor_core::refused(
            "no_such_guide",
            "guide(\"story\") is for turning a recording into a reel, guide(\"edit\") for editing one, guide(\"creative\") for split screens, characters and chat.",
        )),
    }
}

pub const SEARCH: &str = "Look up how to do something with execute, with an example. Read only. Not needed for simple jobs.";

/// (words to match, text)
const TOPICS: &[(&str, &str)] = &[
    (
        "raw footage stretch stretches reel done long recording next minutes progress",
        "A long recording lies after the reel as raw footage, not edited yet; project() says where. t.stretch({minutes:30}) starts the next stretch at its beginning and gives a slice id. Read it all with words(), t.add(m, {from, to, slice:\"s1\"}) for what you keep (none is fine), guide(\"edit\"), then t.done(\"s1\"): the raw footage moves up and the reel opens in the app. Then ask the person; t.good(\"s1\") only when they say so, and t.stretch again.",
    ),
    (
        "slice slices moment moments idea ideas keep drop good again order show watch preview person review approve",
        "Work one slice at a time. t.slices([{name, why, m, from, to}]) lists moments; the person keeps or drops them (t.keep, t.drop). t.add(m, {slice:\"s3\"}) edits one, t.check({slice:\"s3\"}) gives everything heard, t.show(\"s3\") puts it in the app and waits until it can be played. Then stop and ask: good, or change something? Only when they say good, t.good(\"s3\"); to change a good one, t.open_again(\"s3\"). When all are good: t.order([...]), t.check(), t.show(), export. project() says which one they are watching and what is next.",
    ),
    (
        "moment add many order highlight cut together story",
        "t.add(m, {from:\"first words\", to:\"last words\", near:\"1:12:40\"}) puts a moment at the end. Call it for each moment, in the order of the story: const parts = [...]; parts.map(p => t.add(m, p)). {after:\"c3\"} puts it after a clip, {before:\"c3\"} before one, {first:true} at the start, order:\"recording\" where its time in the recording belongs among the clips of the file. A time as from moves back to the start of its sentence, as to forward to its end (the answer says so; {exact:true} keeps it). Cuts land between words by themselves, with air before and after. Read the answer's warn: it says when a moment starts or ends inside a sentence.",
    ),
    (
        "edit edits open timeline new create make name t1 reopen",
        "The project has one edit. const t = timeline() gives it (a name is only for the very first call, which names the edit: timeline(\"Best of\", {shape:\"tall_fit\"})). A second edit is refused: change the one, and the person goes back with undo and history(). Never copy it. Then t.add(...), t.zoom(...) and the rest are commands of t.",
    ),
    (
        "pause pauses silence shorten shorter short length trim breath choppy natural",
        "t.add(m, {..., pauses:\"gentle\"}) shortens the pauses of the pieces it adds, and t.shorten_pauses(clips, \"medium\") does it later on clips you name (leave clips out for all). The same rule as the window: strength gentle, medium or strong, never inside a sentence, a breath is left, and cuts land on the quietest 10 ms. The answer says how many were cut and how many were kept.",
    ),
    (
        "leave out remove words cut trim split delete bin restore shorter length",
        "leave_out:[\"words\", {from:\"a\", to:\"b\"}] in t.add takes words out of a moment. t.cut(\"words\", {why}) cuts words from the edit. t.trim(c, {start, end}) moves the edges, in seconds of the footage or by words: {end: \"though.\"} ends right after them. t.remove(c) switches a clip off, t.remove(\"t2\") puts an edit in the bin; restore(\"t2\") brings an edit back. Nothing is deleted for good.",
    ),
    (
        "zoom push snap face punch",
        "t.zoom({at:\"wait\", until:\"we are fine\", amount:1.4, aim:[0.5,0.35], arrive:0}). arrive 0 snaps, 0.5 to 3 pushes in slowly. box:[l,t,r,b] zooms to a box, parts of the frame. ease: soft, straight, overshoot. The clip's own reframe multiplies with it (1.5x on a 1.25x clip is 1.9x). Over 1.7x looks soft on small video. You cannot find a face: look at a still with look() and give the point.",
    ),
    (
        "text label title words on screen caption",
        "t.text(\"He soared too high\", {at:\"soared\", for:2.5, y:0.2, enter:\"pop\", leave:\"fade\"}). Ways in and out: fade, pop, up, down, left, right, shake. colour:\"#ffcc00\", background:\"#000000\", size:0.09. Under 1.5 s is too short to read. Use cards only when the joke needs them.",
    ),
    (
        "sound effect music hit volume talk library",
        "sounds(\"stop awkward\") lists the app's sounds with when the hit comes. t.sound(\"record_scratch\", {at:\"wait\", volume:80, talk:40}) starts it early so the hit lands on the word; talk is how loud the talking stays. t.music(m, {volume:30, under_talk:40}) is a bed for the whole edit. Your own files: use their ids.",
    ),
    (
        "picture image video overlay place on top card",
        "t.place(m, {at:\"words\", for:3, x:0.8, y:0.25, width:0.3, enter:\"slide_left\"}) puts a picture, gif or second video on top. Sound of a video on top is off unless volume is set.",
    ),
    (
        "captions subtitles burnt words on picture cover hide",
        "t.captions({on:true, look:\"clean|bold|highlight\", words:4}). Streams often print their own captions near the bottom: look() at a frame, and if they are there, t.cover({at:0, for:<length of the edit>, box:[0,0.72,1,1]}) hides them (a blurred box) before captions of your own, or they are drawn on top of each other. A cover that runs past the end is cut at the end of the video. fix_words(m, \"Vidal\", \"Vedal\") corrects a name everywhere. t.hide_words(\"words\") removes words from the captions.",
    ),
    (
        "freeze speed slow fast fade black grey flash shake",
        "t.freeze(c, at, {for:1.5}) holds a frame. t.speed(c, 0.5) is half speed, 2 is double. t.fade(c, {in:0.2, out:0.3}). t.black({at, for}), t.grey({at, for}) go black or black and white. t.flash({at}) and t.shake({at, for:0.4}) are short. Use them rarely, and only where they earn it.",
    ),
    (
        "jump cut reframe same framing hide join",
        "Two pieces of one shot that meet look like a mistake. t.hide_jumps() (= t.reframe(undefined, {scale:1.25, alternate:true})) alternates wide and a little closer on ALL clips; name only some and the warning moves along. t.sound_early(c, 0.2) lets the sound lead the picture. Or put a zoom, a flash or a picture over the join.",
    ),
    (
        "check warnings review verify heard",
        "t.check() gives the length, what will be heard (\"/\" is a cut), and warnings: a cut inside a sentence, a jump cut in the same framing, choppy runs, labels too short, sounds that cover speech. The answer is short: each piece shows only its first and last words ({full:true} gives all). warnings is a list, empty when fine. It warns when the video ends while someone talks, and about the stream's own captions cut off by a reframe. {pictures:true} adds pictures at the joins. It cannot tell how a line was delivered.",
    ),
    (
        "export finish video job wait render",
        "t.export({name:\"Best of\"}) makes the video after the script is saved and waits up to 200 s. A slower video goes on, and the answer names it: j7. Next script: wait_for(\"j7\"); the answer says percent and time left. stop(\"j7\") stops one you started (it then says Cancelled). Export only when the person asked for it; the video is as large as the footage, size:\"1080p\" is a most, upscale:true goes above. Videos per hour and low disk are limited; the answer says when.",
    ),
    (
        "story plan acts premise understand whole recording skim outline ending goal",
        "Story first, in three readings: outline(m, {story:true}) one line per 10 minutes of the whole recording (it asks for all its words and says the wait: call again until complete), skim(m, from, to) one sentence a minute for what is unclear, words(m, from, to) only around the moments you cut. Then t.story({premise, goal, ending, length, acts:[{name, from, to, change, beats:[[\"2:10\", \"first build fails\", \"turn\"]]}], threads}) and tell the person in five lines, ask, stop. t.story() reads it back. guide(\"story\").",
    ),
    (
        "leftover edits bin remove edit clutter stop export cancel",
        "remove_edit(\"t2\") moves an edit to the bin (restore(\"t2\") brings it back). stop(\"j7\") stops a video you started; jobs() then says Cancelled.",
    ),
    (
        "words search read find outline stream long",
        "outline(m) first: a line per 2 minutes. Then words(m, from, to) on the stretches that matter, and find(m, \"phrase\", {near}). Words carry no speaker or tone: viewer chat and the streamer run together. Names may be misheard: fix_words(m, heard, text).",
    ),
    (
        "undo redo back person hand changed left alone history",
        "One script is one undo step. What the person set by hand is left alone, and the answer says so; only person_asked(true) at the top of a script changes it, when the person asked in chat. history() lists the last steps, (undone) ones marked. undo() takes back your own last step; it must be a script of its own, and it refuses the person's steps. restore(\"c13\") brings a removed clip back, restore(\"t2\") an edit.",
    ),
    (
        "time at until near which words twice",
        "at and until: words said on the edit (\"pull up\"), seconds on the edit (12.5 or \"0:12\"), or {clip:\"c3\", at:3723.4} in the footage. If words are said twice, the one nearest the clip you work on is used and the answer says which; with no such clip the error lists the times: add near:seconds or which:2. In t.add, near is a time in the file.",
    ),
    (
        "shape tall vertical square settings fit",
        "timeline(\"Clip\", {shape:\"tall_fit\"}): wide, tall (fills, sides lost), tall_fit (whole picture over a blurred copy), square, portrait. t.settings({volume:90, fit:\"whole\"}).",
    ),
];

/// "shorter" and "shorten" are one word to a person: five letters alike at the start is enough.
fn same_start(a: &str, b: &str) -> bool {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count() >= 5
}

/// The commands a query names, by their own name: `look`, `t.zoom`, `timeline(`.
fn named_commands(query: &str) -> Vec<&'static crate::commands::Command> {
    let mut found: Vec<&'static crate::commands::Command> = Vec::new();
    for token in query
        .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
        .map(|w| w.trim_matches('.').to_lowercase())
    {
        let (on_edit, bare) = match token.strip_prefix("t.") {
            Some(rest) => (true, rest.to_string()),
            None => (false, token.clone()),
        };
        for c in crate::commands::COMMANDS.iter().filter(|c| c.name == bare) {
            let wanted = !on_edit || c.at == crate::commands::Where::Edit;
            if wanted && !found.iter().any(|f| std::ptr::eq(*f, c)) {
                found.push(c);
            }
        }
    }
    found
}

pub fn search(query: &str) -> String {
    let words: Vec<String> = query
        .split_whitespace()
        .map(|w| {
            w.to_lowercase()
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_string()
        })
        .filter(|w| w.len() > 2)
        .collect();
    let matches = |keys: &str| -> usize {
        words
            .iter()
            .filter(|w| {
                keys.split(' ')
                    .filter(|k| !k.is_empty())
                    .any(|k| k.starts_with(w.as_str()) || w.starts_with(k) || same_start(k, w))
            })
            .count()
    };
    let mut scored: Vec<(usize, String)> = TOPICS
        .iter()
        .map(|(keys, text)| (matches(keys), text.to_string()))
        .filter(|(n, _)| *n > 0)
        .collect();
    // A command asked for by its own name comes first, with its arguments and an example.
    let named = named_commands(query);
    for c in crate::commands::COMMANDS {
        if named.iter().any(|f| std::ptr::eq(*f, c)) {
            scored.push((1000, c.text()));
        } else {
            let n = matches(&format!("{} {}", c.name, c.keys));
            if n > 0 {
                scored.push((n, c.text()));
            }
        }
    }
    scored.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    if scored.is_empty() {
        return "Nothing matches. Try one word, or the name of a command: edit, look, moment, pause, zoom, text, sound, picture, captions, speed, jump cut, check, export, words, undo, time, shape.".into();
    }
    // About 400 tokens, whatever the entries are.
    let mut out = String::new();
    for (_, text) in scored.into_iter().take(3) {
        if out.len() + text.len() > 1600 {
            break;
        }
        out.push_str(&text);
        out.push_str("\n\n");
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_short() {
        for query in [
            "zoom",
            "sound music volume",
            "captions words",
            "pause cut moment",
            "x",
        ] {
            assert!(search(query).len() <= 1600, "{query}");
        }
        assert!(search("zoom to a face").contains("t.zoom"));
    }

    #[test]
    fn the_description_is_under_1100_tokens_and_10000_bytes() {
        // Four letters to a token is the usual guess.
        let tokens = EXECUTE.len() / 4;
        assert!((400..=1100).contains(&tokens), "{tokens}");
        assert!(EXECUTE.len() <= 10_000);
    }
}
