//! Loudness for Claude: where the loudest moments of a stretch are, to a tenth of a second, and how much
//! louder than the stretch's usual level. The app keeps the loudness of every 10 ms with the words
//! (`Speech::loudness`, 0 to 100); this is the plain reading of it.

use editor_core::Ticks;
use editor_core::words::{ShownWord, clock};

/// One loud moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Peak {
    /// Seconds in the file, to a tenth.
    pub at: f64,
    /// The level there, over 200 ms.
    pub level: u32,
    /// The usual level of the stretch (its middle value).
    pub usual: u32,
}

/// 200 ms of 10 ms bins.
const WINDOW: usize = 20;
/// A step of 50 ms between the places that are looked at.
const STEP: usize = 5;
/// Two peaks are at least this far apart, in seconds: a yell is one moment, not ten.
const APART: f64 = 3.0;

/// The `most` loudest moments of `from..to` (seconds), in time order. A moment counts only when it is
/// clearly above the usual level (a sixth more, and at least 5 points).
pub fn peaks(loudness: &[u8], from: f64, to: f64, most: usize) -> Vec<Peak> {
    let a = ((from.max(0.0)) * 100.0) as usize;
    let b = ((to * 100.0) as usize).min(loudness.len());
    if b <= a + WINDOW {
        return Vec::new();
    }
    let mut at = Vec::new();
    let mut i = a;
    while i + WINDOW <= b {
        let level = loudness[i..i + WINDOW]
            .iter()
            .map(|l| u32::from(*l))
            .sum::<u32>()
            / WINDOW as u32;
        at.push((i + WINDOW / 2, level));
        i += STEP;
    }
    let mut sorted: Vec<u32> = at.iter().map(|x| x.1).collect();
    sorted.sort_unstable();
    let usual = sorted[sorted.len() / 2];
    let mut ranked = at.clone();
    ranked.sort_by_key(|x| std::cmp::Reverse(x.1));
    let mut found: Vec<Peak> = Vec::new();
    for (bin, level) in ranked {
        if found.len() >= most {
            break;
        }
        if level < usual + 5 || u64::from(level) * 6 < u64::from(usual) * 7 {
            break;
        }
        let secs = bin as f64 / 100.0;
        if found.iter().all(|p| (p.at - secs).abs() >= APART) {
            found.push(Peak {
                at: (secs * 10.0).round() / 10.0,
                level,
                usual,
            });
        }
    }
    found.sort_by(|x, y| x.at.total_cmp(&y.at));
    found
}

/// "1:02:03.4" with the tenth.
pub fn precise(seconds: f64) -> String {
    let tenths = (seconds * 10.0).round() as i64;
    format!(
        "{}.{}",
        clock(Ticks::from_seconds((tenths / 10) as f64)),
        tenths % 10
    )
}

/// The words said around a moment: up to four before and four after, as one short text.
pub fn words_at(words: &[ShownWord], at: f64) -> String {
    let n = words.partition_point(|w| w.start.seconds() < at);
    let from = n.saturating_sub(4);
    let to = (n + 4).min(words.len());
    words[from..to]
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// One line for a peak.
pub fn line(p: &Peak, words: &[ShownWord]) -> String {
    format!(
        "[{}] level {} (usual {}, +{}): {}",
        precise(p.at),
        p.level,
        p.usual,
        p.level - p.usual,
        words_at(words, p.at)
    )
}
