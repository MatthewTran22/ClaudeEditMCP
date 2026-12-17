//! Finding and reading spoken words. Shared by the Words panel, captions and Claude.

use serde::{Deserialize, Serialize};

use crate::library::{Speech, Word};
use crate::project::{Media, WordKey};
use crate::time::{TICKS_PER_SECOND, Ticks};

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
        let Some(fix) = media.word_fixes.iter().find(|f| f.first <= key && f.last >= key) else {
            let Word { start, end, text, .. } = heard[i].clone();
            shown.push(ShownWord { key, start, end, text, fixed: false });
            i += 1;
            continue;
        };
        let after = i + heard[i..].iter().take_while(|w| w.key() <= fix.last).count();
        // The new words share the time of the old ones evenly.
        let (start, end) = (heard[i].start, heard[after - 1].end);
        let new: Vec<&str> = fix.text.split_whitespace().collect();
        let each = (end - start).0 / new.len().max(1) as i64;
        for (n, text) in new.iter().enumerate() {
            let start = start + Ticks(each * n as i64);
            shown.push(ShownWord { key, start, end: start + Ticks(each), text: text.to_string(), fixed: true });
        }
        i = after;
    }
    shown
}

/// A word without capitals or punctuation, for comparing.
pub fn plain(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Every place a phrase is heard: its first and last word.
pub fn find_all(speech: &Speech, phrase: &str) -> Vec<(WordKey, WordKey)> {
    let wanted: Vec<String> = phrase.split_whitespace().map(plain).filter(|w| !w.is_empty()).collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let fits = |group: &&[Word]| group.iter().zip(&wanted).all(|(word, want)| plain(&word.text) == *want);
    speech.words.windows(wanted.len()).filter(fits).map(|g| (g[0].key(), g[g.len() - 1].key())).collect()
}

pub fn ends_sentence(text: &str) -> bool {
    text.trim_end_matches(['"', '\'', ')']).ends_with(['.', '?', '!'])
}

/// "1:02:03", always whole seconds.
pub fn clock(t: Ticks) -> String {
    let s = (t.0.max(0)) / TICKS_PER_SECOND;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// Reads "1:02:03", "62:03", "3723" or "3723.5".
pub fn read_clock(text: &str) -> Option<Ticks> {
    let mut total = 0.0;
    for part in text.trim().split(':') {
        let n: f64 = part.parse().ok().filter(|n: &f64| n.is_finite() && *n >= 0.0)?;
        total = total * 60.0 + n;
    }
    Some(Ticks::from_seconds(total))
}
