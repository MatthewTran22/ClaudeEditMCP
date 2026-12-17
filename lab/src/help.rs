// What the search tool knows: the details that are too long for the description of execute.

/// Command or subject, other words people may use for it, and the explanation.
const PAGES: &[(&str, &str, &str)] = &[
    ("open_video(path)", "open load file start video listen transcribe", "Opens a video file on this computer; returns the same as status(). Call it first in a script. A new video is listened to once, a few minutes for a long one: end the script, then run status({wait: 100}) until ready is true. Opening the video that is already open does nothing."),
    ("status({wait})", "progress ready export finished file path folder where problem list clips", "Returns {video, length, words, ready, folder, clips: [{name, seconds, start, file}], now, problem}. length and start are seconds in the original. file is a name inside folder, or \"being made\". now and problem appear only when there is something to say. wait: wait up to that many seconds (at most 100) for listening and exports to finish. This does not use up script time."),
    ("read_words(start, end)", "read transcript text words speech lines full whole", "Returns text. Each line starts with its time, like [1:02:03]. (loud) marks a sudden jump in sound, often a laugh or a shout. Any length, but one answer holds about 75 minutes of talking. Speech to text makes mistakes: trust the sense over odd words."),
    ("search_words(words, {around, most})", "find search phrase quote callback said mention several", "words: one phrase, or a list of phrases. Capitals and punctuation do not matter, but words must match whole and in order. around: words shown on each side (12). most: results to give (25). Returns [{at, text}], at in seconds. A hit already inside the text before it is skipped; use around: 0 to count every one."),
    ("loud_moments({start, end, most})", "loud laugh scream shout noise volume energy peaks", "Returns [{at, jump, text}] in order of time: the strongest sudden jumps in sound, with what is said from 8 seconds before to 5 after. most: 25. Music and crashes count too, so read the words before choosing."),
    ("word_times(start, end)", "exact timing each word precise gap silence", "Returns [{start, end, text}] for every word, in seconds. Meant for calculating inside a script, such as finding long pauses. Printing it costs many tokens."),
    ("make_clip({...})", "make create cut clip trim first last words title why long", "name and why are needed: why is one sentence for the person. first_words and last_words: copy 3 to 6 words exactly as read_words shows them; the clip starts and ends right on them. start and end are then only rough (within a minute) and can be left out: first_words must then be said only once in the video, and last_words is the first time after the start. With only times, cuts land between whole words. Returns {name, seconds, cuts, heard}; a slash in heard marks a cut. Check that the first line makes sense to a stranger and the ending lands. The same name replaces the clip. The video file is made in the background."),
    ("leave_out", "remove part middle skip rambling boring tangent cut inside filler", "Option of make_clip and change_clip: a list of parts to take out. Each is {first_words, last_words}, {start, end} in the original video, or a mix. first_words alone takes out just those words. Example: leave_out: [{first_words: \"anyway so the\", last_words: \"back to it\"}]."),
    ("longest_pause", "pauses silence shorten tighten snappy faster pace dead air gaps", "Option of make_clip and change_clip: shorten silences longer than this many seconds (0.2 to 30). 0.8 feels snappy. Leave it out to keep the natural timing, which is better for jokes."),
    ("shape", "vertical tall tiktok shorts reels crop portrait aspect 9:16 landscape", "Option of make_clip and change_clip. \"original\"; \"tall_fit\": tall, the whole picture with a blurred copy above and below, nothing lost; \"tall_crop\": tall, only the middle, bigger but the sides are lost. For TikTok and Shorts use a tall one. Look first if words or faces may be near the sides."),
    ("captions", "subtitles captions text on screen burned", "Option of make_clip and change_clip: captions: true. Look at the video first, because some already have the words on screen."),
    ("change_clip(name, {...})", "change edit update rename longer shorter adjust fix", "Give only what changes: any option of make_clip, also name to rename. null takes an option away. A new start replaces the old first_words, and a new end the old last_words. New first_words or last_words are looked for within a minute of the old edge. leave_out replaces the whole old list. Returns the same as make_clip."),
    ("delete_clip(name)", "delete remove clip undo", "Deletes the clip and its video file. The original video is never touched. There is no undo."),
    ("look(times)", "see picture image frame screenshot still visual", "1 to 8 times: attaches one sheet of small pictures of the original video, each stamped with its time. At most 6 pictures per script, with check_clip counted. Read first; look only when the picture matters."),
    ("check_clip(name)", "check preview verify finished picture result quality", "Attaches 4 small pictures of the finished clip: start, two in between, end. May be called in the script that makes the clip: the answer then waits until the file is ready. Useful with captions or a tall shape, otherwise not needed."),
    ("clock(seconds), sec(text), log(...)", "time convert format print debug console helper", "clock(3723) gives \"1:02:03\"; sec(\"1:02:03\") gives 3723, needed before adding to a text time. log adds a line to the answer, as does console.log."),
    ("limits", "limit memory timeout slow size error fail maximum", "A script gets 5 seconds of its own time, 64 MB and 60,000 letters of answer. Waiting for pictures and exports is not counted, up to 150 seconds. If a script fails, nothing it did is kept. There is no network, file access, require or timers."),
    ("choosing the best moments", "best funny moments highlights viral find choose pick good clips workflow", "Read the real words of the whole video, about 75 minutes per script; loud moments and searches alone miss quiet jokes. Pick moments with a set-up and an ending that a stranger understands. Then make all clips in one script and return what each one says."),
];

/// Words that fit every page, so they say nothing about which one is wanted.
const EVERYWHERE: &[&str] = &["video", "videos", "clip", "clips", "the", "and", "how", "for", "with"];

pub fn search(query: &str) -> String {
    let query = query.to_lowercase();
    let wanted: Vec<&str> = query.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| w.len() > 2 && !EVERYWHERE.contains(w)).collect();
    let score = |(title, other, text): &(&str, &str, &str)| -> usize {
        let points = |w: &&str| match () {
            _ if title.contains(*w) => 6,
            _ if other.split(' ').any(|o| o.starts_with(*w) || w.starts_with(o)) => 4,
            _ if text.to_lowercase().contains(*w) => 1,
            _ => 0,
        };
        wanted.iter().map(points).sum()
    };
    let mut pages: Vec<_> = PAGES.iter().map(|p| (score(p), p)).filter(|p| p.0 > 0).collect();
    pages.sort_by_key(|p| std::cmp::Reverse(p.0));
    let best = pages.first().map_or(0, |p| p.0);
    let close = pages.iter().filter(|p| p.0 * 2 > best).take(3);
    let shown: Vec<String> = close.map(|(_, (title, _, text))| format!("{title}\n{text}")).collect();
    if shown.is_empty() {
        let titles: Vec<&str> = PAGES.iter().map(|p| p.0).collect();
        return format!("Nothing about that. This looks up commands only; to find something said in the video, use search_words in execute. Subjects: {}", titles.join("; "));
    }
    shown.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::search;

    #[test]
    fn finds_the_right_page_first() {
        for (query, title) in [("vertical video", "shape"), ("open a video", "open_video"), ("best moments", "choosing"), ("subtitles", "captions"), ("remove a boring part", "leave_out"), ("rename a clip", "change_clip"), ("shorten pauses", "longest_pause"), ("make_clip", "make_clip")] {
            assert!(search(query).starts_with(title), "{query}: {}", search(query));
        }
        assert!(search("blockchain").starts_with("Nothing"));
    }
}
