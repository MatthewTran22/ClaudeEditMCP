// What we know about one long video, and the clips made from it. No video work happens here.
use std::path::{Path, PathBuf};

use rmcp::schemars;
use serde::{Deserialize, Serialize};

/// One spoken word and when it was said, in seconds.
#[derive(Clone, Serialize, Deserialize)]
pub struct Word {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// A stretch of the original video that plays in a clip.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub start: f64,
    pub end: f64,
}

/// How the finished picture is framed.
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    /// Same as the original video
    #[default]
    Original,
    /// Tall, with the whole picture in the middle and a blurred copy of it above and below. Nothing is lost.
    TallFit,
    /// Tall, showing only the middle of the picture. Bigger, but the sides are lost.
    TallCrop,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Clip {
    pub name: String,
    pub why: String,
    pub pieces: Vec<Piece>,
    pub captions: bool,
    #[serde(default)]
    pub shape: Shape,
    /// File name of the finished clip, once it has been exported
    pub file: Option<String>,
    /// What Claude asked for, so a change only has to name what is different
    #[serde(default)]
    pub made_from: serde_json::Value,
}

impl Clip {
    pub fn length(&self) -> f64 {
        self.pieces.iter().map(|p| p.end - p.start).sum()
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Project {
    pub source: PathBuf,
    pub length: f64,
    pub words: Vec<Word>,
    /// Loudness of every second, 0 to 100
    pub loudness: Vec<u8>,
    pub clips: Vec<Clip>,
}

impl Project {
    pub fn load(folder: &Path) -> Option<Project> {
        let mut project: Project = serde_json::from_str(&std::fs::read_to_string(folder.join("project.json")).ok()?).ok()?;
        fix_long_words(&mut project.words);
        Some(project)
    }

    /// Write to a second file first, so a crash can never leave half a project.
    pub fn save(&self, folder: &Path) -> std::io::Result<()> {
        let draft = folder.join("project.json.new");
        std::fs::write(&draft, serde_json::to_string(self)?)?;
        std::fs::rename(draft, folder.join("project.json"))
    }

    pub fn words_between(&self, from: f64, to: f64) -> &[Word] {
        let a = self.words.partition_point(|w| w.end <= from);
        let b = self.words.partition_point(|w| w.start < to);
        &self.words[a..b.max(a)]
    }

    /// Seconds that are much louder than the half minute around them.
    fn is_loud(&self, second: usize) -> bool {
        let Some(&now) = self.loudness.get(second) else { return false };
        let around = &self.loudness[second.saturating_sub(15)..(second + 15).min(self.loudness.len())];
        let average = around.iter().map(|&x| x as f64).sum::<f64>() / around.len() as f64;
        now as f64 > average + 12.0
    }

    /// The words as short lines with a time in front. This is most of what an AI reads, so it is kept compact.
    pub fn transcript(&self, from: f64, to: f64) -> String {
        let mut out = String::new();
        let mut line_start: Option<f64> = None;
        let mut last_end = from;
        for w in self.words_between(from, to) {
            let pause = w.start - last_end;
            let sentence_over = out.ends_with(['.', '?', '!']);
            let new_line = match line_start {
                None => true,
                Some(s) => pause > 2.0 || (sentence_over && w.start - s > 8.0) || w.start - s > 25.0,
            };
            if new_line {
                if !out.is_empty() {
                    out.push('\n');
                }
                if pause > 4.0 {
                    out += &format!("({pause:.0}s without talking)\n");
                }
                out += &format!("[{}]", clock(w.start));
                let second = w.start as usize;
                if (second..second + 8).any(|s| self.is_loud(s)) {
                    out += " (loud)";
                }
                line_start = Some(w.start);
            }
            out.push(' ');
            out += &w.text;
            last_end = w.end;
        }
        out
    }

    /// Turn "from here to there, without these bits" into exact pieces that never cut a word in half.
    pub fn pieces(&self, from: f64, to: f64, leave_out: &[Piece], longest_pause: Option<f64>) -> Vec<Piece> {
        let middle = |w: &Word| (w.start + w.end) / 2.0;
        let stays = |w: &Word| {
            let m = middle(w);
            m >= from && m <= to && !leave_out.iter().any(|r| m > r.start && m < r.end)
        };
        // Places in the word list of every word that stays.
        let kept: Vec<usize> = (0..self.words.len()).filter(|&i| stays(&self.words[i])).collect();
        let (Some(&first), Some(&last)) = (kept.first(), kept.last()) else {
            // Nobody talks here, so cut exactly where asked.
            return if leave_out.is_empty() { vec![Piece { start: from, end: to }] } else { Vec::new() };
        };
        // How much air there is before and after a word, until its neighbour.
        let before = |i: usize| if i == 0 { self.words[0].start } else { (self.words[i].start - self.words[i - 1].end).max(0.0) };
        let after = |i: usize| self.words.get(i + 1).map_or(self.length, |n| n.start) - self.words[i].end;

        let mut pieces = Vec::new();
        let mut start = self.words[first].start - before(first).min(0.15);
        for pair in kept.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let words_removed = b != a + 1;
            let gap = self.words[b].start - self.words[a].end;
            if !words_removed && !longest_pause.is_some_and(|most| gap > most) {
                continue;
            }
            // Half of a short gap each, so two pieces never share the same sound.
            let share = if words_removed { 1.0 } else { 0.5 };
            pieces.push(Piece { start, end: self.words[a].end + (after(a).max(0.0) * share).min(0.2) });
            start = self.words[b].start - (before(b) * share).min(0.12);
        }
        pieces.push(Piece { start, end: self.words[last].end + after(last).clamp(0.0, 0.35) });
        pieces.retain(|p| p.end - p.start > 0.05);
        pieces
    }

    /// Where a phrase is said, closest to a given time and within a minute of it: start and end.
    pub fn find_phrase(&self, phrase: &str, near: f64) -> Option<(f64, f64)> {
        let wanted: Vec<String> = phrase.split_whitespace().map(plain).filter(|w| !w.is_empty()).collect();
        if wanted.is_empty() {
            return None;
        }
        let a = self.words.partition_point(|w| w.end < near - 60.0);
        let b = self.words.partition_point(|w| w.start < near + 60.0);
        let here = &self.words[a..b.max(a)];
        let hits = here.windows(wanted.len()).filter(|group| group.iter().zip(&wanted).all(|(w, want)| plain(&w.text) == *want));
        hits.map(|g| (g[0].start, g[g.len() - 1].end)).min_by(|x, y| (x.0 - near).abs().total_cmp(&(y.0 - near).abs()))
    }

    /// What someone would hear in a clip. A slash marks every cut.
    pub fn spoken(&self, clip: &Clip) -> String {
        let one = |p: &Piece| {
            let inside = self.words_between(p.start, p.end).iter().filter(|w| {
                let m = (w.start + w.end) / 2.0;
                m > p.start && m < p.end
            });
            inside.map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
        };
        clip.pieces.iter().map(one).collect::<Vec<_>>().join(" / ")
    }
}

/// A word without capitals or punctuation, for comparing.
pub fn plain(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

/// Speech to text sometimes hides a silence inside a word, such as six seconds for "McDonald's".
/// Shrink those words to a believable length, so the silence shows up as a pause that can be cut.
pub fn fix_long_words(words: &mut [Word]) {
    for i in 0..words.len() {
        let believable = 0.35 + 0.09 * words[i].text.chars().count() as f64;
        if words[i].end - words[i].start <= believable + 0.4 {
            continue;
        }
        // After a finished sentence the silence comes first, so the word is at the end. Otherwise it comes after.
        let starts_sentence = i == 0 || words[i - 1].text.ends_with(['.', '?', '!']);
        if starts_sentence {
            words[i].start = words[i].end - believable;
        } else {
            words[i].end = words[i].start + believable;
        }
    }
}

pub fn clock(s: f64) -> String {
    let s = s.max(0.0) as u64;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// Reads "1:02:03", "62:03", "3723" or "3723.5".
pub fn seconds(text: &str) -> Option<f64> {
    let mut total = 0.0;
    for part in text.trim().split(':') {
        let n: f64 = part.parse().ok().filter(|n: &f64| n.is_finite() && *n >= 0.0)?;
        total = total * 60.0 + n;
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn talk(words: &[(f64, f64, &str)]) -> Project {
        let words = words.iter().map(|w| Word { start: w.0, end: w.1, text: w.2.into() }).collect();
        Project { length: 100.0, words, ..Default::default() }
    }

    #[test]
    fn reads_times() {
        assert_eq!(seconds("1:02:03"), Some(3723.0));
        assert_eq!(seconds("62:03.5"), Some(3723.5));
        assert_eq!(seconds("abc"), None);
        assert_eq!(seconds("-5"), None);
    }

    #[test]
    fn removed_words_are_gone_and_kept_words_are_whole() {
        let p = talk(&[(10.0, 10.5, "keep"), (10.6, 11.0, "this"), (11.1, 11.5, "not"), (11.6, 12.0, "this"), (12.1, 12.6, "but"), (12.7, 13.0, "yes")]);
        let pieces = p.pieces(10.0, 13.5, &[Piece { start: 11.05, end: 12.05 }], None);
        assert_eq!(pieces.len(), 2);
        assert!(pieces[0].end >= 11.0 && pieces[0].end <= 11.1);
        assert!(pieces[1].start >= 12.0 && pieces[1].start <= 12.1);
        let clip = Clip { name: "a".into(), why: String::new(), pieces, captions: false, shape: Shape::Original, file: None, made_from: Default::default() };
        assert_eq!(p.spoken(&clip), "keep this / but yes");
    }

    #[test]
    fn long_pauses_shrink_only_when_asked() {
        let p = talk(&[(10.0, 10.5, "one"), (15.0, 15.5, "two")]);
        assert_eq!(p.pieces(9.0, 16.0, &[], None).len(), 1);
        let tight = p.pieces(9.0, 16.0, &[], Some(0.8));
        assert_eq!(tight.len(), 2);
        assert!(tight.iter().map(|x| x.end - x.start).sum::<f64>() < 2.0);
    }

    #[test]
    fn silence_hidden_in_a_word_becomes_a_pause() {
        let mut p = talk(&[(33.75, 34.27, "oven."), (34.27, 40.2, "McDonald's"), (40.2, 40.5, "didn't")]);
        fix_long_words(&mut p.words);
        assert!(p.words[1].start > 38.5 && p.words[1].end == 40.2);
        assert!(p.words[0].end == 34.27 && p.words[2].start == 40.2);
    }

    #[test]
    fn finds_the_closest_time_a_phrase_is_said() {
        let p = talk(&[(5.0, 5.3, "Pull"), (5.3, 5.6, "up!"), (30.0, 30.3, "pull"), (30.3, 30.6, "up")]);
        assert_eq!(p.find_phrase("Pull up", 28.0), Some((30.0, 30.6)));
        assert_eq!(p.find_phrase("pull over", 28.0), None);
    }

    #[test]
    fn a_silent_stretch_can_still_be_a_clip() {
        assert_eq!(talk(&[]).pieces(5.0, 8.0, &[], None).len(), 1);
    }
}
