//! Whisper's words, with their times checked against the sound (ENGINE.md section 6).
//!
//! Whisper's own times can be seconds off near pauses. With `-dtw` they are good to about 50 ms but
//! late by a steady amount, and pauses can still hide inside words. So: measure the delay on this
//! recording, take it off, and push word edges out of quiet.

use editor_core::{Span, Ticks, Word};
use serde_json::Value;

use crate::ears::{Ears, FRAME};

/// A word as heard, in seconds of the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// 10 ms in ticks. Two words can never start closer than this, because a word is named by its start
/// in hundredths of a second.
const TEN_MS: i64 = 7_056_000;
/// What to take off when this recording gave too few clear starts to measure it.
pub const USUAL_DELAY: f64 = 0.10;

/// Words from Whisper's `-ojf` file, times in seconds from the start of what Whisper heard.
pub fn parse(json: &[u8]) -> Result<Vec<Heard>, String> {
    let all: Value = serde_json::from_slice(json)
        .map_err(|e| format!("Whisper's answer was not readable: {e}"))?;
    let segments = all["transcription"]
        .as_array()
        .ok_or("Whisper gave no transcription")?;
    // Whisper writes t_dtw in hundredths of a second. Decide from the data in case it is not.
    let per_unit = dtw_unit(segments);
    let mut words: Vec<Heard> = Vec::new();
    let mut open = false;
    for token in segments
        .iter()
        .flat_map(|s| s["tokens"].as_array().into_iter().flatten())
    {
        let text = token["text"].as_str().unwrap_or("");
        if text.starts_with("[_") || text.starts_with("<|") || text.trim().is_empty() {
            continue;
        }
        let dtw = token["t_dtw"].as_f64().filter(|t| *t >= 0.0);
        let from = token["offsets"]["from"].as_f64().unwrap_or(0.0) / 1000.0;
        let at = dtw.map_or(from, |t| t * per_unit);
        let new_word = text.starts_with(' ') || !open;
        let letters = text.chars().any(char::is_alphanumeric);
        if new_word && letters {
            words.push(Heard {
                start: at,
                end: at,
                text: text.trim().to_string(),
            });
            open = true;
        } else if let Some(last) = words.last_mut() {
            // A piece of the same word, or punctuation after it.
            last.text.push_str(text.trim());
        }
    }
    // A word is over when the next begins, or soon after it starts if nothing follows.
    for i in 0..words.len() {
        let own = (0.07 * words[i].text.chars().count() as f64).clamp(0.15, 0.6);
        let next = words.get(i + 1).map(|w| w.start);
        words[i].end = match next {
            Some(n) if n - words[i].start < own + 0.35 => n,
            _ => words[i].start + own,
        };
    }
    words.retain(|w| !is_noise(&w.text));
    Ok(words)
}

/// Seconds per unit of `t_dtw`. 0.01 is what Whisper writes; test it against the token times that
/// are always in milliseconds.
fn dtw_unit(segments: &[Value]) -> f64 {
    let (mut as_cs, mut as_ms) = (Vec::new(), Vec::new());
    for token in segments
        .iter()
        .flat_map(|s| s["tokens"].as_array().into_iter().flatten())
    {
        let (Some(dtw), Some(from)) = (
            token["t_dtw"].as_f64().filter(|t| *t > 0.0),
            token["offsets"]["from"].as_f64(),
        ) else {
            continue;
        };
        as_cs.push((dtw * 10.0 - from).abs());
        as_ms.push((dtw - from).abs());
    }
    let median = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied().unwrap_or(f64::MAX)
    };
    if median(&mut as_ms) < median(&mut as_cs) {
        0.001
    } else {
        0.01
    }
}

/// Sound effects in brackets, music notes, and the like are not words.
fn is_noise(text: &str) -> bool {
    let t = text.trim();
    t.starts_with(['[', '(', '♪', '*']) || !t.chars().any(char::is_alphanumeric)
}

/// What the correction found out, besides the words.
pub struct Corrected {
    pub words: Vec<Word>,
    /// How late Whisper was, measured here. None when there were too few clear starts.
    pub delay: Option<f64>,
}

/// Check the words against the sound. `known_delay` is what earlier parts of this recording gave.
/// `heard` times are in seconds of the whole file. Words that begin outside `[from, to)` are left out.
pub fn correct(
    heard: &[Heard],
    ears: &Ears,
    from: f64,
    to: f64,
    known_delay: Option<f64>,
) -> Corrected {
    let measured = measure_delay(heard, ears);
    let delay = measured.or(known_delay).unwrap_or(USUAL_DELAY);
    Corrected {
        words: place_words(heard, ears, from, to, delay),
        delay: measured,
    }
}

/// The same check with a delay that is already known. Nothing is measured, so times that did not come
/// from Whisper's `-dtw` are not shifted. For the test-only `seed_words` example.
pub fn correct_at_delay(heard: &[Heard], ears: &Ears, from: f64, to: f64, delay: f64) -> Vec<Word> {
    place_words(heard, ears, from, to, delay)
}

fn place_words(heard: &[Heard], ears: &Ears, from: f64, to: f64, delay: f64) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    for w in heard
        .iter()
        .filter(|w| w.start - delay >= from - 0.2 && w.start - delay < to)
    {
        let (mut start, mut end) = ((w.start - delay).max(0.0), (w.end - delay).max(0.0));
        let unsure = ears.is_level(start) && ears.is_level(end);
        if !unsure {
            (start, end) = match leave_quiet(ears, start, end) {
                Some(moved) => moved,
                // The whole word lies in quiet. Right after a pause it is a word placed too early, so it
                // goes to the end of the pause. Deep inside a long one nobody said it: Whisper makes
                // words up over silence.
                None => match ears.quiet_at((start + end) / 2.0) {
                    Some((_, quiet_end)) if quiet_end - end <= 0.5 => {
                        (quiet_end, quiet_end + (end - start))
                    }
                    _ => continue,
                },
            };
        }
        words.push(Word {
            start: Ticks::from_seconds(start),
            end: Ticks::from_seconds(end.max(start + 0.03)),
            text: w.text.clone(),
            unsure,
        });
    }
    keep_in_order(&mut words);
    words.retain(|w| w.start.seconds() >= from && w.start.seconds() < to);
    words
}

/// Starts that follow a clear pause show how late Whisper is: the voice begins where the quiet ends.
fn measure_delay(heard: &[Heard], ears: &Ears) -> Option<f64> {
    let mut late: Vec<f64> = Vec::new();
    let mut previous_end = f64::MIN;
    for w in heard {
        let after_pause = ears
            .quiet_between(w.start - 1.0, w.start + 0.4)
            .iter()
            .find(|q| {
                let end = q.1 as f64 * FRAME;
                q.1 - q.0 >= 30 && end <= w.start + 0.4 && end > w.start - 1.0 && end > previous_end
            });
        if let Some(q) = after_pause {
            late.push(w.start - q.1 as f64 * FRAME);
        }
        previous_end = w.end;
    }
    // Words that begin after the quiet ended cannot be told from words said late, so only take
    // starts at most 0.4 s after, and need enough of them to trust.
    late.retain(|d| (-0.1..0.4).contains(d));
    if late.len() < 8 {
        return None;
    }
    late.sort_by(f64::total_cmp);
    Some(late[late.len() / 2].max(0.0))
}

/// Take the quiet out of a word: if a pause lies inside it or at its edge, keep the longest voiced
/// piece. None when there is nothing voiced.
fn leave_quiet(ears: &Ears, start: f64, end: f64) -> Option<(f64, f64)> {
    let mut pieces = Vec::new();
    let mut at = start;
    for q in ears.quiet_between(start, end) {
        let (qs, qe) = (q.0 as f64 * FRAME, q.1 as f64 * FRAME);
        if qs > at {
            pieces.push((at, qs.min(end)));
        }
        at = at.max(qe);
    }
    if at < end {
        pieces.push((at, end));
    }
    pieces
        .into_iter()
        .filter(|p| p.1 - p.0 >= 0.03)
        .max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
}

/// Each word starts at least 10 ms after the one before, and ends no later than the next starts.
fn keep_in_order(words: &mut [Word]) {
    words.sort_by_key(|w| w.start);
    let mut i = 1;
    while i < words.len() {
        let floor = words[i - 1].start.0 + TEN_MS;
        if words[i].start.0 < floor {
            words[i].start = Ticks(floor);
        }
        if words[i - 1].end > words[i].start {
            words[i - 1].end = words[i].start;
        }
        i += 1;
    }
    for w in words.iter_mut() {
        if w.end.0 < w.start.0 + TEN_MS {
            w.end = Ticks(w.start.0 + TEN_MS);
        }
    }
}

pub fn span_of(from: f64, to: f64) -> Span {
    Span {
        from: Ticks::from_seconds(from),
        to: Ticks::from_seconds(to),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ears_with_pauses(pauses: &[(f64, f64)], seconds: f64) -> Ears {
        let n = (seconds / FRAME) as usize;
        let mut l = vec![70u8; n];
        for &(a, b) in pauses {
            l[(a / FRAME) as usize..(b / FRAME) as usize].fill(5);
        }
        Ears::new(l)
    }

    fn word(start: f64, end: f64, text: &str) -> Heard {
        Heard {
            start,
            end,
            text: text.into(),
        }
    }

    #[test]
    fn a_word_that_starts_in_a_pause_moves_to_its_end() {
        let ears = ears_with_pauses(&[(10.0, 12.0)], 30.0);
        // Whisper says "Captain" begins at 11.65 (after the delay), inside the pause. Without delay known, 0.10 is taken off.
        let out = correct(
            &[word(11.75, 12.3, "Captain"), word(12.6, 13.0, "said")],
            &ears,
            0.0,
            30.0,
            Some(0.1),
        );
        let first = &out.words[0];
        assert!(
            (first.start.seconds() - 12.0).abs() < 0.02,
            "{}",
            first.start.seconds()
        );
        assert!(out.words[1].start > first.start);
    }

    #[test]
    fn a_pause_inside_a_word_is_not_part_of_it() {
        let ears = ears_with_pauses(&[(5.0, 7.0)], 20.0);
        let out = correct(&[word(4.2, 8.0, "really")], &ears, 0.0, 20.0, Some(0.0));
        let w = &out.words[0];
        // 0.8 s before the pause, 1.0 s after: the longer part is kept.
        assert!((w.start.seconds() - 7.0).abs() < 0.02 && (w.end.seconds() - 8.0).abs() < 0.02);
    }

    #[test]
    fn invented_words_over_silence_are_dropped() {
        let ears = ears_with_pauses(&[(5.0, 9.0)], 20.0);
        let out = correct(
            &[word(6.0, 6.5, "Thanks"), word(9.2, 9.6, "ok")],
            &ears,
            0.0,
            20.0,
            Some(0.0),
        );
        assert_eq!(out.words.len(), 1);
        assert_eq!(out.words[0].text, "ok");
    }

    #[test]
    fn words_start_at_least_ten_ms_apart() {
        let ears = ears_with_pauses(&[], 20.0);
        let all: Vec<Heard> = (0..6)
            .map(|i| word(3.0 + f64::from(i) * 0.001, 3.5, "a"))
            .collect();
        let out = correct(&all, &ears, 0.0, 20.0, Some(0.0));
        for pair in out.words.windows(2) {
            assert!(pair[1].start.0 - pair[0].start.0 >= TEN_MS);
            assert_ne!(pair[0].key(), pair[1].key());
        }
    }

    #[test]
    fn level_sound_leaves_times_alone_and_says_unsure() {
        let ears = Ears::new(vec![60; 3000]);
        let out = correct(&[word(10.0, 10.4, "la")], &ears, 0.0, 30.0, Some(0.0));
        assert!(out.words[0].unsure);
        assert!((out.words[0].start.seconds() - 10.0).abs() < 0.001);
    }

    #[test]
    fn delay_is_measured_from_starts_after_pauses() {
        // Ten pauses, and a word each time that Whisper puts 0.2 s late.
        let pauses: Vec<(f64, f64)> = (0..10)
            .map(|i| (10.0 + f64::from(i) * 5.0, 11.0 + f64::from(i) * 5.0))
            .collect();
        let ears = ears_with_pauses(&pauses, 80.0);
        let heard: Vec<Heard> = pauses
            .iter()
            .map(|p| word(p.1 + 0.2, p.1 + 0.6, "word"))
            .collect();
        let out = correct(&heard, &ears, 0.0, 80.0, None);
        assert!((out.delay.unwrap_or(0.0) - 0.2).abs() < 0.02);
        assert!((out.words[0].start.seconds() - 11.0).abs() < 0.03);
    }

    #[test]
    fn reads_whispers_file() {
        let json =
            br#"{"transcription":[{"offsets":{"from":0,"to":2000},"text":" Hi there.","tokens":[
          {"text":"[_BEG_]","offsets":{"from":0,"to":0},"t_dtw":-1},
          {"text":" Hi","offsets":{"from":100,"to":300},"t_dtw":12},
          {"text":" there","offsets":{"from":400,"to":900},"t_dtw":55},
          {"text":".","offsets":{"from":900,"to":900},"t_dtw":60},
          {"text":" [MUSIC]","offsets":{"from":1000,"to":1900},"t_dtw":100}]}]}"#;
        let words = parse(json).unwrap_or_default();
        assert_eq!(
            words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(),
            ["Hi", "there."]
        );
        assert!((words[0].start - 0.12).abs() < 1e-9 && (words[1].start - 0.55).abs() < 1e-9);
    }
}
