//! Finding and reading spoken words. Shared by the Words panel, captions and Claude.

use serde::{Deserialize, Serialize};

use crate::layout::{Layout, runs_on};
use crate::library::{Library, Span, Speech, Word};
use crate::project::{Clip, ClipId, Media, Project, Source, Timeline, WordKey};
use crate::refused::{Refused, refused};
use crate::time::{Frames, TICKS_PER_SECOND, Ticks};

/// A word as it is shown, after spelling fixes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShownWord {
    /// The heard word it came from. Two shown words can come from the same one.
    pub key: WordKey,
    pub start: Ticks,
    pub end: Ticks,
    pub text: String,
    /// Someone changed how it is written.
    pub fixed: bool,
}

/// The words whose middle lies in a stretch of the file.
pub fn words_in(speech: &Speech, from: Ticks, to: Ticks) -> &[Word] {
    let a = speech.words.partition_point(|w| w.middle() < from);
    let b = speech.words.partition_point(|w| w.middle() < to);
    &speech.words[a..b.max(a)]
}

/// The same stretch with spelling fixes put in.
pub fn shown_words(media: &Media, speech: &Speech, from: Ticks, to: Ticks) -> Vec<ShownWord> {
    let heard = words_in(speech, from, to);
    let mut shown = Vec::with_capacity(heard.len());
    let mut i = 0;
    while i < heard.len() {
        let key = heard[i].key();
        let Some(fix) = media
            .word_fixes
            .iter()
            .find(|f| f.first <= key && f.last >= key)
        else {
            let Word {
                start, end, text, ..
            } = heard[i].clone();
            shown.push(ShownWord {
                key,
                start,
                end,
                text,
                fixed: false,
            });
            i += 1;
            continue;
        };
        let after = i + heard[i..]
            .iter()
            .take_while(|w| w.key() <= fix.last)
            .count();
        // The new words share the time of the old ones evenly.
        let (start, end) = (heard[i].start, heard[after - 1].end);
        let new: Vec<&str> = fix.text.split_whitespace().collect();
        let each = (end - start).0 / new.len().max(1) as i64;
        for (n, text) in new.iter().enumerate() {
            let start = start + Ticks(each * n as i64);
            shown.push(ShownWord {
                key,
                start,
                end: start + Ticks(each),
                text: text.to_string(),
                fixed: true,
            });
        }
        i = after;
    }
    shown
}

/// A word without capitals or punctuation, for comparing.
pub fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Every place a phrase is heard: its first and last word.
pub fn find_all(speech: &Speech, phrase: &str) -> Vec<(WordKey, WordKey)> {
    let wanted: Vec<String> = phrase
        .split_whitespace()
        .map(plain)
        .filter(|w| !w.is_empty())
        .collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let fits = |group: &&[Word]| {
        group
            .iter()
            .zip(&wanted)
            .all(|(word, want)| plain(&word.text) == *want)
    };
    speech
        .words
        .windows(wanted.len())
        .filter(fits)
        .map(|g| (g[0].key(), g[g.len() - 1].key()))
        .collect()
}

pub fn ends_sentence(text: &str) -> bool {
    text.trim_end_matches(['"', '\'', ')'])
        .ends_with(['.', '?', '!'])
}

/// "1:02:03", always whole seconds.
pub fn clock(t: Ticks) -> String {
    let s = (t.0.max(0)) / TICKS_PER_SECOND;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Reads "1:02:03", "62:03", "3723" or "3723.5".
pub fn read_clock(text: &str) -> Option<Ticks> {
    let mut total = 0.0;
    for part in text.trim().split(':') {
        let n: f64 = part
            .parse()
            .ok()
            .filter(|n: &f64| n.is_finite() && *n >= 0.0)?;
        total = total * 60.0 + n;
    }
    Some(Ticks::from_seconds(total))
}

// ---- Where to cut ----

/// Loudness is kept for every 10 ms.
const BIN: i64 = TICKS_PER_SECOND / 100;

/// The quietest 10 ms between `from` and `to`; when several are equally quiet, the one nearest `prefer`.
/// Without loudness (not measured yet) it is `prefer` itself.
pub fn quietest(speech: &Speech, from: Ticks, to: Ticks, prefer: Ticks) -> Ticks {
    let prefer = Ticks(prefer.0.clamp(from.0, to.0.max(from.0)));
    let first = (from.0.max(0) / BIN) as usize;
    let last = ((to.0.max(0) / BIN) as usize).min(speech.loudness.len().saturating_sub(1));
    if speech.loudness.is_empty() || first > last {
        return prefer;
    }
    let middle = |bin: usize| Ticks(bin as i64 * BIN + BIN / 2);
    let best =
        (first..=last).min_by_key(|&bin| (speech.loudness[bin], (middle(bin).0 - prefer.0).abs()));
    best.map_or(prefer, |bin| {
        Ticks(middle(bin).0.clamp(from.0, to.0.max(from.0)))
    })
}

/// The index of the word that says this key. Words are in time order, so the keys are too.
pub fn word_index(speech: &Speech, key: WordKey) -> Option<usize> {
    let at = speech.words.partition_point(|w| w.key() < key);
    speech.words.get(at).filter(|w| w.key() == key).map(|_| at)
}

/// The longest stretch of real silence (from the sound, not from Whisper) that overlaps `from` to `to`,
/// as far as `reach` allows. Silence has no talking in it, so it may reach past the words.
fn silence_between(speech: &Speech, from: Ticks, to: Ticks, reach: Span) -> Option<Span> {
    let first = speech.quiet.partition_point(|q| q.to <= from);
    let inside = speech.quiet[first..].iter().take_while(|q| q.from < to);
    let clipped = inside.map(|q| Span {
        from: q.from.max(reach.from),
        to: q.to.min(reach.to),
    });
    clipped
        .filter(|q| q.to > q.from)
        .max_by_key(|q| q.to.0 - q.from.0)
}

/// Whisper often puts a silence inside the word before it, so the gap between two words is looked
/// for in the sound. This is the stretch where nobody talks between word `i - 1` and word `i`.
fn pause_before(speech: &Speech, i: usize) -> Span {
    let word = &speech.words[i];
    let Some(before) = i.checked_sub(1).map(|p| &speech.words[p]) else {
        let from = Ticks((word.start.0 - TICKS_PER_SECOND).max(0));
        let reach = Span { from, to: word.end };
        return silence_between(speech, from, word.middle(), reach).unwrap_or(Span {
            from: Ticks(word.start.0.max(0)),
            to: word.start,
        });
    };
    let reach = Span {
        from: before.start,
        to: word.end,
    };
    if let Some(quiet) = silence_between(speech, before.middle(), word.middle(), reach) {
        return quiet;
    }
    // No silence was heard: use the gap between the words, or the point between them if they overlap.
    let (a, b) = (before.end.min(word.start), before.end.max(word.start));
    Span { from: a, to: b }
}

const AIR: f64 = 0.15;

/// Where to cut so that a piece starts just before word `i`, with a little air.
pub fn cut_before(speech: &Speech, i: usize) -> Ticks {
    let pause = pause_before(speech, i);
    let target = Ticks((pause.to.0 - Ticks::from_seconds(AIR).0).max(pause.from.0));
    quietest(
        speech,
        target - Ticks(5 * BIN),
        target + Ticks(5 * BIN),
        target,
    )
    .clamp_to(pause)
}

/// Where to cut so that a piece ends just after word `i`.
pub fn cut_after(speech: &Speech, i: usize) -> Ticks {
    let pause = if i + 1 < speech.words.len() {
        pause_before(speech, i + 1)
    } else {
        let end = speech.words[i].end;
        Span {
            from: end,
            to: end + Ticks(TICKS_PER_SECOND),
        }
    };
    let target = Ticks((pause.from.0 + Ticks::from_seconds(AIR).0).min(pause.to.0));
    quietest(
        speech,
        target - Ticks(5 * BIN),
        target + Ticks(5 * BIN),
        target,
    )
    .clamp_to(pause)
}

/// The best place to cut between two words that follow each other: the quietest 10 ms of the pause.
pub fn cut_between(speech: &Speech, second: usize) -> Ticks {
    let pause = pause_before(speech, second);
    let middle = Ticks((pause.from.0 + pause.to.0) / 2);
    quietest(speech, pause.from, pause.to, middle)
}

impl Ticks {
    fn clamp_to(self, span: Span) -> Ticks {
        Ticks(self.0.clamp(span.from.0, span.to.0.max(span.from.0)))
    }
}

/// The stretch of the file that says the words from `first` to `last`, cut at quiet places, never
/// in the middle of a word.
pub fn span_of_words(speech: &Speech, first: WordKey, last: WordKey) -> Result<Span, Refused> {
    let (Some(a), Some(b)) = (word_index(speech, first), word_index(speech, last)) else {
        return Err(refused(
            "no_such_word",
            "Those words are not in the written words. They may not be heard yet.",
        ));
    };
    if a > b {
        return Err(refused(
            "words_backwards",
            "The last word comes before the first.",
        ));
    }
    Ok(Span {
        from: cut_before(speech, a),
        to: cut_after(speech, b),
    })
}

// ---- Finding a phrase ----

/// Where a phrase is said.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub first: WordKey,
    pub last: WordKey,
    /// When its first word starts and its last word ends.
    pub from: Ticks,
    pub to: Ticks,
    /// The words as heard.
    pub text: String,
    /// How many places say it, before one was chosen.
    pub places: usize,
}

/// Every place a phrase is said, as the index of its first and last word.
fn occurrences(speech: &Speech, phrase: &str) -> Vec<(usize, usize)> {
    let wanted: Vec<String> = phrase
        .split_whitespace()
        .map(plain)
        .filter(|w| !w.is_empty())
        .collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let fits = |at: &usize| {
        speech.words[*at..]
            .iter()
            .zip(&wanted)
            .all(|(word, want)| plain(&word.text) == *want)
    };
    let starts = 0..(speech.words.len() + 1).saturating_sub(wanted.len());
    starts
        .filter(fits)
        .map(|at| (at, at + wanted.len() - 1))
        .collect()
}

fn found(speech: &Speech, (a, b): (usize, usize), places: usize) -> Found {
    let text = speech.words[a..=b]
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    Found {
        first: speech.words[a].key(),
        last: speech.words[b].key(),
        from: speech.words[a].start,
        to: speech.words[b].end,
        text,
        places,
    }
}

/// Find a phrase. With `near` the closest place wins; without it, a phrase said twice is refused,
/// and the answer lists the times so that Claude can add `near`.
pub fn find_near(speech: &Speech, phrase: &str, near: Option<Ticks>) -> Result<Found, Refused> {
    let all = occurrences(speech, phrase);
    let start_of = |p: &(usize, usize)| speech.words[p.0].start;
    let chosen = match (near, all.len()) {
        (_, 0) => {
            return Err(refused(
                "words_not_found",
                format!("\"{phrase}\" is not in the words. Try fewer words, or search with find."),
            ));
        }
        (None, 1) => all[0],
        (None, _) => {
            let mut times: Vec<String> = all.iter().take(4).map(|p| clock(start_of(p))).collect();
            if all.len() > 4 {
                times.push(format!("{} more", all.len() - 4));
            }
            return Err(refused(
                "words_found_twice",
                format!("\"{phrase}\" is said at {}. Add near.", times.join(", ")),
            ));
        }
        (Some(near), _) => *all
            .iter()
            .min_by_key(|p| (start_of(p).0 - near.0).abs())
            .unwrap_or(&all[0]),
    };
    Ok(found(speech, chosen, all.len()))
}

/// From the first words to the last words, as Claude names a moment: "from so the alarm goes off to
/// we are fine". The ending is the first place after the start that says the last words.
pub fn find_range(
    speech: &Speech,
    from_words: &str,
    to_words: &str,
    near: Option<Ticks>,
) -> Result<Found, Refused> {
    let start = find_near(speech, from_words, near)?;
    let begins = word_index(speech, start.first).unwrap_or(0);
    let ends = occurrences(speech, to_words);
    let Some(end) = ends.iter().find(|p| {
        p.0 >= begins && p.1 >= begins + from_words.split_whitespace().count().saturating_sub(1)
    }) else {
        return Err(refused(
            "words_not_found",
            format!(
                "\"{to_words}\" is not said after \"{from_words}\" at {}.",
                clock(start.from)
            ),
        ));
    };
    let mut all = found(speech, (begins, end.1), ends.len());
    all.places = start.places;
    Ok(all)
}

// ---- A short map of a long file ----

/// One line for each stretch of a file: where it starts, how it opens, and its rarest words.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutlineLine {
    pub at: Ticks,
    pub words: usize,
    /// "1:02:00 so the alarm goes off and... [alarm, frog]"
    pub text: String,
}

const OPENING_WORDS: usize = 9;
const RARE_WORDS: usize = 4;

/// Reading a 2.5 hour stream costs far too much, so Claude reads this first: about 70 short lines, then
/// the words around the parts that look good. The rarest words of a stretch tell what happens in it.
pub fn outline(speech: &Speech, every: Ticks) -> Vec<OutlineLine> {
    let step = every.0.max(1);
    let mut stretches: Vec<(i64, Vec<&Word>)> = Vec::new();
    for word in &speech.words {
        let number = word.start.0.max(0) / step;
        match stretches.last_mut() {
            Some((n, words)) if *n == number => words.push(word),
            _ => stretches.push((number, vec![word])),
        }
    }
    // In how many stretches each word is said. Said in all of them, it tells nothing.
    let mut spread: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (_, words) in &stretches {
        let seen: std::collections::HashSet<String> =
            words.iter().map(|w| plain(&w.text)).collect();
        for word in seen {
            *spread.entry(word).or_default() += 1;
        }
    }
    let total = stretches.len().max(1) as f64;
    let mut lines = Vec::new();
    for (number, words) in &stretches {
        let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for word in words {
            *counts.entry(plain(&word.text)).or_default() += 1;
        }
        let score = |word: &String| counts[word] as f64 * (total / spread[word] as f64).ln();
        let mut rare: Vec<&String> = counts
            .keys()
            .filter(|w| w.chars().count() >= 5 && spread[*w] * 4 <= stretches.len().max(4))
            .collect();
        rare.sort_by(|a, b| score(b).total_cmp(&score(a)).then(a.cmp(b)));
        let rare: Vec<&str> = rare
            .into_iter()
            .take(RARE_WORDS)
            .map(String::as_str)
            .collect();
        let opening: Vec<&str> = words
            .iter()
            .take(OPENING_WORDS)
            .map(|w| w.text.as_str())
            .collect();
        let mut text = format!("{} {}", clock(Ticks(number * step)), opening.join(" "));
        if words.len() > OPENING_WORDS {
            text.push_str("...");
        }
        if !rare.is_empty() {
            text.push_str(&format!(" [{}]", rare.join(", ")));
        }
        lines.push(OutlineLine {
            at: Ticks(number * step),
            words: words.len(),
            text,
        });
    }
    lines
}

// ---- Safe cut places for a moment: whole sentences (T1) ----

/// Most words a sentence is searched for, either way, before giving up on its edge.
const LONGEST_SENTENCE: usize = 80;

/// A moment `from` to `to` moved out to whole sentences: `from` back to where its sentence starts and
/// `to` forward to where its sentence ends, at quiet places. Where no words are known there, or a time
/// is outside all words, it stays. `from_moved` and `to_moved` say how far each went, for the answer
/// ("to moved to 1:02:07, end of sentence").
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapped {
    pub span: Span,
    pub from_moved: Ticks,
    pub to_moved: Ticks,
}

pub fn snap_to_sentences(speech: &Speech, from: Ticks, to: Ticks) -> Snapped {
    let words = &speech.words;
    let mut span = Span { from, to };
    // The word being said at `from` (or the next one), and at `to` (or the one before).
    let first = words.partition_point(|w| w.end < from);
    let last = words.partition_point(|w| w.start <= to).checked_sub(1);
    if let (Some(first), Some(last)) = (Some(first).filter(|i| *i < words.len()), last) {
        // A start already at a sentence start stays; else it goes back to it.
        let mut start = first;
        while start > 0
            && first - start < LONGEST_SENTENCE
            && !ends_sentence(&words[start - 1].text)
        {
            start -= 1;
        }
        if start < first || words[first].start < from {
            span.from = cut_before(speech, start).min(from);
        }
        // An end that already is a sentence end stays; else it goes on to it.
        let mut end = last.max(first);
        while end + 1 < words.len()
            && end - last.max(first) < LONGEST_SENTENCE
            && !ends_sentence(&words[end].text)
        {
            end += 1;
        }
        if !(end == last && ends_sentence(&words[last].text)) || words[last].end > to {
            span.to = cut_after(speech, end).max(to);
        }
    }
    Snapped {
        span,
        from_moved: from - span.from,
        to_moved: span.to - to,
    }
}

// ---- A map of a whole recording, for the story (T12) ----

/// Words that say what someone is about to do, and how it went. Lower case; `'` for every apostrophe.
const PLANS: [&str; 7] = [
    "i'm gonna",
    "i am going to",
    "let's",
    "we need to",
    "the plan",
    "i want to",
    "how do i",
];
const RESULTS: [&str; 7] = [
    "it works",
    "it doesn't",
    "finally",
    "we did it",
    "i give up",
    "what the",
    "it's working",
];
const LAUGHS: [&str; 5] = ["lol", "haha", "hahaha", "lmao", "[laughter]"];
/// A quiet stretch this long is someone away from the keyboard.
pub const AFK: f64 = 60.0;

/// One line for a stretch of a recording, for working out its story: what the words are about, what
/// they say they are doing, how it went, laughs and long quiet. No ranking: facts only.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoryLine {
    pub at: Ticks,
    pub words: usize,
    pub rare: Vec<String>,
    /// Sentences about what they are going to do (at most 2, cut short).
    pub plans: Vec<String>,
    /// Sentences about how it went (at most 2, cut short).
    pub results: Vec<String>,
    pub laughs: usize,
    /// The longest quiet stretch inside it, if at least `AFK` seconds.
    pub away: Option<Ticks>,
    /// "1:02:00 words 412 | plan: let's build the thing | went: it doesn't work | laughs 3 | away 4:10 | [alarm, frog]"
    pub text: String,
}

fn sentences(words: &[&Word]) -> Vec<String> {
    let mut out = Vec::new();
    let mut now: Vec<&str> = Vec::new();
    for w in words {
        now.push(&w.text);
        if ends_sentence(&w.text) {
            out.push(now.join(" "));
            now.clear();
        }
    }
    if !now.is_empty() {
        out.push(now.join(" "));
    }
    out
}

fn short(text: &str) -> String {
    let t = text.trim();
    if t.chars().count() <= 90 {
        t.to_string()
    } else {
        format!("{}...", t.chars().take(87).collect::<String>().trim_end())
    }
}

/// `outline` for story first: one line per `every` (10 minutes is the plan).
pub fn story_outline(speech: &Speech, every: Ticks) -> Vec<StoryLine> {
    let step = every.0.max(1);
    let plain_lines = outline(speech, every);
    let mut lines = Vec::new();
    for base in plain_lines {
        let (from, to) = (base.at, Ticks(base.at.0 + step));
        let words: Vec<&Word> = words_in(speech, from, to).iter().collect();
        let lower = |s: &String| s.to_lowercase().replace('\u{2019}', "'");
        let mut plans = Vec::new();
        let mut results = Vec::new();
        for s in sentences(&words) {
            let l = lower(&s);
            if plans.len() < 2 && PLANS.iter().any(|p| l.contains(p)) {
                plans.push(short(&s));
            } else if results.len() < 2 && RESULTS.iter().any(|p| l.contains(p)) {
                results.push(short(&s));
            }
        }
        let laughs = words
            .iter()
            .filter(|w| LAUGHS.contains(&plain(&w.text).as_str()))
            .count();
        let away = speech
            .quiet
            .iter()
            .filter(|q| q.from >= from && q.from < to)
            .map(|q| q.length())
            .filter(|l| l.seconds() >= AFK)
            .max();
        let rare: Vec<String> = base
            .text
            .rsplit_once(" [")
            .map(|(_, r)| {
                r.trim_end_matches(']')
                    .split(", ")
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default();
        let mut text = format!("{} words {}", clock(from), words.len());
        if !plans.is_empty() {
            text.push_str(&format!(" | plan: {}", plans.join(" / ")));
        }
        if !results.is_empty() {
            text.push_str(&format!(" | went: {}", results.join(" / ")));
        }
        if laughs > 0 {
            text.push_str(&format!(" | laughs {laughs}"));
        }
        if let Some(a) = away {
            text.push_str(&format!(" | away {}", clock(a)));
        }
        if !rare.is_empty() {
            text.push_str(&format!(" | [{}]", rare.join(", ")));
        }
        lines.push(StoryLine {
            at: from,
            words: words.len(),
            rare,
            plans,
            results,
            laughs,
            away,
            text,
        });
    }
    lines
}

// ---- What a timeline will say ----

/// The words heard from one run of clips, with no cut inside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Said {
    /// The first clip of the run.
    pub clip: ClipId,
    pub from: Frames,
    pub text: String,
}

/// What the finished video says, in order. A new entry starts at every cut, so Claude can check that
/// no word was lost and no half-sentence was left, without listening.
pub fn will_say(project: &Project, library: &Library, t: &Timeline, layout: &Layout) -> Vec<Said> {
    let mut said: Vec<Said> = Vec::new();
    let mut before: Option<&Clip> = None;
    for placed in &layout.clips {
        let clip = &t.main[placed.index];
        let words = match clip.source {
            Source::Media(id) => project
                .media(id)
                .zip(library.speech.get(&id))
                .map(|(m, s)| shown_words(m, s, clip.start, clip.end(t.rate))),
            _ => None,
        };
        let text = words
            .unwrap_or_default()
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let continues = before.is_some_and(|b| runs_on(b, clip, t.rate));
        before = Some(clip);
        match said.last_mut() {
            Some(last) if continues => {
                if !text.is_empty() {
                    last.text = format!("{} {text}", last.text).trim().to_string();
                }
            }
            _ if text.is_empty() => {}
            _ => said.push(Said {
                clip: clip.id,
                from: placed.from,
                text,
            }),
        }
    }
    said
}

/// The same, as one line with "/" at every cut.
pub fn will_say_line(said: &[Said]) -> String {
    said.iter()
        .map(|s| s.text.as_str())
        .collect::<Vec<_>>()
        .join(" / ")
}
