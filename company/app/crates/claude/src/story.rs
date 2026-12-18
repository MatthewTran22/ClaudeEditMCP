//! Story first (CREATIVE.md, section D): the three ways to read a long recording without reading all of
//! it, and the plan Claude writes down before it cuts.
//!
//! Level 1, `outline(m, {story:true})`: one line per ten minutes. Level 2, `skim(m, from, to)`: one
//! sentence a minute. Level 3, `words(m, from, to)`, is in `host.rs`. All of these are plain functions
//! over the words, so that they are tested without a project.
//!
//! The plan itself (`t.story`) is core's `Timeline::story`, set with `Command::SetStory`.

use std::collections::HashMap;

use editor_core::words::{ShownWord, clock, ends_sentence, plain};
use editor_core::{Act, Beat, BeatKind, Frames, MediaId, Rate, Story, Ticks};
use serde_json::Value;

use crate::host::{Res, bad, media_id, ticks};

/// A stretch in the story outline: ten minutes.
pub const STORY_STEP: f64 = 600.0;
/// `skim` reads at most this much at a time.
pub const MOST_SKIM: f64 = 3.0 * 3600.0;
/// A quiet stretch at least this long is shown (somebody is away, or the game is loading).
const LONG_QUIET: f64 = 90.0;

/// What people say when they tell what they are about to do.
const PLANS: &[&str] = &[
    "im gonna",
    "im going to",
    "i am going to",
    "lets",
    "let us",
    "we need to",
    "we gotta",
    "i need to",
    "the plan",
    "i want to",
    "how do i",
    "how do we",
];
/// What people say when they tell how it went.
const RESULTS: &[&str] = &[
    "it works",
    "it worked",
    "it doesnt work",
    "it didnt work",
    "it broke",
    "its broken",
    "finally",
    "we did it",
    "i give up",
    "what the",
];

/// One sentence of the recording.
struct Sentence<'a> {
    from: Ticks,
    words: &'a [ShownWord],
    /// Lower case, no punctuation, one space between words, one space at each end: for `contains`.
    flat: String,
}

fn sentences(words: &[ShownWord]) -> Vec<Sentence<'_>> {
    let mut found = Vec::new();
    let mut from = 0;
    for (i, w) in words.iter().enumerate() {
        let last = i + 1 == words.len();
        let gap = !last && (words[i + 1].start - w.end).seconds() > 1.5;
        if ends_sentence(&w.text) || gap || last || i + 1 - from >= 40 {
            let part = &words[from..=i];
            let flat: String = part
                .iter()
                .map(|w| plain(&w.text))
                .collect::<Vec<_>>()
                .join(" ");
            found.push(Sentence {
                from: part[0].start,
                words: part,
                flat: format!(" {flat} "),
            });
            from = i + 1;
        }
    }
    found
}

fn says(s: &Sentence, phrases: &[&str]) -> bool {
    phrases.iter().any(|p| s.flat.contains(&format!(" {p} ")))
}

fn is_laugh(word: &str) -> bool {
    let p = plain(word);
    p.starts_with("haha") || p.starts_with("lol") || p.starts_with("lmao") || p.starts_with("laugh")
}

/// The sentence as Claude will read it: at most `most` words, and the time it starts.
fn shorten(s: &Sentence, most: usize) -> String {
    let text: Vec<&str> = s.words.iter().take(most).map(|w| w.text.as_str()).collect();
    let more = if s.words.len() > most { "..." } else { "" };
    format!("{}{more}", text.join(" "))
}

/// One line per `step` seconds of a file of `length` seconds. About 60 tokens a line: 8.5 hours are 51
/// lines, about 3,000 tokens.
pub fn outline_lines(words: &[ShownWord], length: f64, step: f64) -> Vec<String> {
    let windows = (length / step).ceil().max(1.0) as usize;
    let at = |s: f64| words.partition_point(|w| w.start.seconds() < s);
    // In how many windows each word is said. Said in many of them, it tells nothing.
    let mut spread: HashMap<String, usize> = HashMap::new();
    let mut counts: Vec<HashMap<String, usize>> = Vec::new();
    for n in 0..windows {
        let part = &words[at(n as f64 * step)..at((n + 1) as f64 * step)];
        let mut c: HashMap<String, usize> = HashMap::new();
        for w in part {
            *c.entry(plain(&w.text)).or_default() += 1;
        }
        for k in c.keys() {
            *spread.entry(k.clone()).or_default() += 1;
        }
        counts.push(c);
    }
    let sentences = sentences(words);
    let mut lines = Vec::new();
    for (n, counted) in counts.iter().enumerate() {
        let (from, to) = (n as f64 * step, (n as f64 + 1.0) * step);
        let part = &words[at(from)..at(to)];
        let head = format!(
            "{} | {} words",
            clock(Ticks::from_seconds(from)),
            part.len()
        );
        if part.is_empty() {
            lines.push(format!("{head} | quiet"));
            continue;
        }
        let mut rare: Vec<&String> = counted
            .keys()
            .filter(|w| w.chars().count() >= 5 && spread[*w] * 4 <= windows.max(4))
            .collect();
        let score = |w: &String| counted[w] as f64 * (windows as f64 / spread[w] as f64).ln();
        rare.sort_by(|a, b| score(b).total_cmp(&score(a)).then(a.cmp(b)));
        let topics: Vec<&str> = rare.into_iter().take(5).map(String::as_str).collect();
        let mine: Vec<&Sentence> = sentences
            .iter()
            .filter(|s| s.from.seconds() >= from && s.from.seconds() < to)
            .collect();
        let pick = |phrases: &[&str]| -> Vec<String> {
            mine.iter()
                .filter(|s| s.words.len() >= 4 && says(s, phrases))
                .take(2)
                .map(|s| format!("\"{}\"", shorten(s, 12)))
                .collect()
        };
        let mut line = head;
        if !topics.is_empty() {
            line.push_str(&format!(" | topics: {}", topics.join(", ")));
        }
        let (plan, result) = (pick(PLANS), pick(RESULTS));
        if !plan.is_empty() {
            line.push_str(&format!(" | says it will: {}", plan.join(" ")));
        }
        if !result.is_empty() {
            line.push_str(&format!(" | how it went: {}", result.join(" ")));
        }
        let laughs = part.iter().filter(|w| is_laugh(&w.text)).count();
        if laughs > 0 {
            line.push_str(&format!(" | laughs {laughs}"));
        }
        // The longest silence, with the edges of the window: a stretch that is quiet to its end counts.
        let mut quiet = (part[0].start.seconds() - from).max(0.0);
        for pair in part.windows(2) {
            quiet = quiet.max((pair[1].start - pair[0].end).seconds());
        }
        quiet = quiet.max((to.min(length) - part[part.len() - 1].end.seconds()).max(0.0));
        if quiet >= LONG_QUIET {
            line.push_str(&format!(" | quiet {} min", (quiet / 60.0).round() as u32));
        }
        lines.push(line);
    }
    lines
}

/// One sentence a minute from `from` to `to`: the one with most to it. A laugh in it or right after,
/// shouting, a plan or a result and some length all count. Plain text, one line each, with its time.
pub fn skim_text(words: &[ShownWord], from: Ticks, to: Ticks) -> String {
    let all = sentences(words);
    let mut lines = Vec::new();
    let mut minute = (from.seconds() / 60.0).floor() as i64;
    let last = (to.seconds() / 60.0).ceil() as i64;
    while minute < last {
        let (a, b) = ((minute * 60) as f64, ((minute + 1) * 60) as f64);
        let (a, b) = (a.max(from.seconds()), b.min(to.seconds()));
        let mut best: Option<(f64, &Sentence)> = None;
        for (i, s) in all.iter().enumerate() {
            if s.from.seconds() < a || s.from.seconds() >= b || s.words.len() < 5 {
                continue;
            }
            let near_laugh = |s: &Sentence| s.words.iter().any(|w| is_laugh(&w.text));
            let laughed = near_laugh(s) || all.get(i + 1).is_some_and(near_laugh);
            let shouted = s.words.iter().any(|w| w.text.contains('!'));
            let score = 4.0 * f64::from(u8::from(laughed))
                + 2.0 * f64::from(u8::from(shouted))
                + f64::from(u8::from(says(s, PLANS) || says(s, RESULTS)))
                + s.words.len().min(20) as f64 / 20.0;
            if best.is_none_or(|(top, _)| score > top) {
                best = Some((score, s));
            }
        }
        if let Some((_, s)) = best {
            lines.push(format!("[{}] {}", clock(s.from), shorten(s, 20)));
        }
        minute += 1;
    }
    if lines.is_empty() {
        "(nothing said in this stretch)".to_string()
    } else {
        lines.join("\n")
    }
}

// ---- The plan: core's `Timeline::story`, set with `Command::SetStory` (one undo step) ----

fn text_of(o: &Value, key: &str) -> String {
    o.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

/// What Claude wrote, as core's `Story`. `default_media` is the file the acts are in when they do not say.
pub fn story_from(o: &Value, default_media: Option<MediaId>, rate: Rate) -> Res<Story> {
    let premise = text_of(o, "premise");
    if premise.is_empty() {
        return Err(bad(
            "t.story({premise, goal, ending, length, acts, threads}): the premise is what this video is about, one sentence.",
        ));
    }
    let acts_in = o.get("acts").and_then(Value::as_array).ok_or_else(|| {
        bad("t.story needs acts: [{name, from, to, change, beats:[[time, what, kind]]}], 3 to 6 of them.")
    })?;
    if acts_in.is_empty() {
        return Err(bad("t.story needs at least one act."));
    }
    let top_media = o.get("m").map(media_id).transpose()?.or(default_media);
    let mut acts = Vec::new();
    for (n, a) in acts_in.iter().enumerate() {
        let name = text_of(a, "name");
        if name.is_empty() {
            return Err(bad(format!("Act {} has no name.", n + 1)));
        }
        let media = a
            .get("m")
            .map(media_id)
            .transpose()?
            .or(top_media)
            .ok_or_else(|| bad(format!("Act \"{name}\": which file? Add m:\"m2\".")))?;
        let (from, to) = match (a.get("from"), a.get("to")) {
            (Some(f), Some(t)) => (ticks(f)?, ticks(t)?),
            _ => {
                return Err(bad(format!(
                    "Act \"{name}\" needs from and to: where it is in the recording."
                )));
            }
        };
        let mut beats = Vec::new();
        for b in a
            .get("beats")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let (at, what, kind) = match b {
                Value::Array(l) => (
                    l.first().cloned().unwrap_or(Value::Null),
                    l.get(1).and_then(Value::as_str).unwrap_or("").to_string(),
                    l.get(2)
                        .and_then(Value::as_str)
                        .unwrap_or("turn")
                        .to_string(),
                ),
                other => (
                    other.get("at").cloned().unwrap_or(Value::Null),
                    text_of(other, "what"),
                    other
                        .get("kind")
                        .and_then(Value::as_str)
                        .unwrap_or("turn")
                        .to_string(),
                ),
            };
            let kind = match kind.as_str() {
                "setup" => BeatKind::Setup,
                "turn" => BeatKind::Turn,
                "payoff" => BeatKind::Payoff,
                "breather" => BeatKind::Breather,
                other => {
                    return Err(bad(format!(
                        "Beat \"{what}\": kind is setup, turn, payoff or breather, not \"{other}\"."
                    )));
                }
            };
            beats.push(Beat {
                at: ticks(&at)?,
                what,
                kind,
            });
        }
        acts.push(Act {
            name,
            from: (media, from),
            to,
            change: text_of(a, "change"),
            beats,
        });
    }
    let length_goal = match o.get("length") {
        Some(v) if !v.is_null() => Frames::from_seconds(ticks(v)?.seconds(), rate),
        _ => Frames::ZERO,
    };
    let threads = o
        .get("threads")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|t| t.as_str().map(str::to_string))
        .collect();
    Ok(Story {
        premise,
        goal: text_of(o, "goal"),
        ending: text_of(o, "ending"),
        length_goal,
        acts,
        threads,
    })
}

/// The plan in a few lines, as `t.story()` reads it back.
pub fn story_text(story: &Story, rate: Rate) -> String {
    let mut lines = vec![format!("premise: {}", story.premise)];
    if !story.goal.is_empty() {
        lines.push(format!("goal: {}", story.goal));
    }
    if !story.ending.is_empty() {
        lines.push(format!("ending: {}", story.ending));
    }
    if story.length_goal > Frames::ZERO {
        lines.push(format!(
            "length: {}",
            clock(Ticks::from_seconds(story.length_goal.seconds(rate)))
        ));
    }
    for (n, a) in story.acts.iter().enumerate() {
        let beats: Vec<String> = a
            .beats
            .iter()
            .map(|b| {
                format!(
                    "{} {} ({})",
                    clock(b.at),
                    b.what,
                    format!("{:?}", b.kind).to_lowercase()
                )
            })
            .collect();
        lines.push(format!(
            "act {} \"{}\" {} to {}: {}{}",
            n + 1,
            a.name,
            clock(a.from.1),
            clock(a.to),
            a.change,
            if beats.is_empty() {
                String::new()
            } else {
                format!(" | beats: {}", beats.join("; "))
            }
        ));
    }
    if !story.threads.is_empty() {
        lines.push(format!("threads: {}", story.threads.join("; ")));
    }
    lines.join("\n")
}

/// What Claude is told after it writes the plan: tell the person, then stop.
pub fn after_plan(story: &Story) -> String {
    let acts = story.acts.len();
    let few = if (3..=6).contains(&acts) {
        String::new()
    } else {
        format!(" ({acts} acts: 3 to 6 is usual.)")
    };
    format!(
        "Plan saved with the edit (one undo step).{few} Say it in your reply too: five short lines (what it is about, the goal, the acts, how it ends, the length). Ask: cut to this plan, or change it? Then stop and wait, unless the person said \"just make it\" or \"do all of it\"."
    )
}
