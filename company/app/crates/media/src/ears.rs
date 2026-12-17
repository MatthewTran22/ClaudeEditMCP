//! What the sound itself says, apart from Whisper: how loud every 10 ms is, where it is quiet, and
//! where it is too even to tell. Whisper's word times are checked against this.

use editor_core::{Span, Ticks};

/// A frame is 10 ms long.
pub const FRAME: f64 = 0.01;
/// Quiet shorter than this is a breath or a hard consonant, not a pause.
pub const QUIET_FRAMES: usize = 12;
/// How far around a moment loudness is compared: 6 seconds each way.
const AROUND: usize = 600;

pub struct Ears {
    pub loudness: Vec<u8>,
    /// Runs of quiet of 120 ms or more, in frames, `[from, to)`.
    pub quiet: Vec<(usize, usize)>,
    /// For every second: the sound is too even to judge, such as loud music all the way.
    level: Vec<bool>,
}

impl Ears {
    pub fn new(loudness: Vec<u8>) -> Ears {
        let seconds = loudness.len().div_ceil(100);
        let mut is_quiet = vec![false; loudness.len()];
        let mut level = vec![false; seconds];
        let mut window = Vec::new();
        for (second, flat) in level.iter_mut().enumerate() {
            let middle = second * 100 + 50;
            let from = middle.saturating_sub(AROUND);
            let to = (middle + AROUND).min(loudness.len());
            window.clear();
            window.extend_from_slice(&loudness[from..to]);
            let (low, high) = (percentile(&mut window, 2), percentile(&mut window, 90));
            // Speech over silence swings by 30 or more, and even dense speech has a pause in 12 seconds. Music at one level swings by little. A low of 2 percent: a pause may be a small part of the window.
            if high.saturating_sub(low) < 10 {
                *flat = true;
                continue;
            }
            let threshold = low as f32 + 0.35 * (high - low) as f32;
            let end = ((second + 1) * 100).min(loudness.len());
            for i in second * 100..end {
                is_quiet[i] = (loudness[i] as f32) < threshold;
            }
        }
        Ears {
            quiet: runs(&is_quiet),
            loudness,
            level,
        }
    }

    pub fn is_level(&self, at: f64) -> bool {
        self.level
            .get(at.max(0.0) as usize)
            .copied()
            .unwrap_or(true)
    }

    /// The quiet run that holds this time, as seconds.
    pub fn quiet_at(&self, at: f64) -> Option<(f64, f64)> {
        let frame = (at / FRAME).floor().max(0.0) as usize;
        let i = self.quiet.partition_point(|q| q.1 <= frame);
        let q = self.quiet.get(i).filter(|q| q.0 <= frame)?;
        Some((q.0 as f64 * FRAME, q.1 as f64 * FRAME))
    }

    /// Quiet runs that touch `[from, to)` seconds.
    pub fn quiet_between(&self, from: f64, to: f64) -> &[(usize, usize)] {
        let (a, b) = (
            (from / FRAME).max(0.0) as usize,
            (to / FRAME).max(0.0) as usize,
        );
        let first = self.quiet.partition_point(|q| q.1 <= a);
        let last = self.quiet.partition_point(|q| q.0 < b);
        &self.quiet[first..last.max(first)]
    }

    /// Quiet runs inside a stretch of the file, as the app wants them.
    pub fn quiet_spans(&self, from: f64, to: f64) -> Vec<Span> {
        self.quiet_between(from, to)
            .iter()
            .map(|q| Span {
                from: Ticks::from_seconds(q.0 as f64 * FRAME),
                to: Ticks::from_seconds(q.1 as f64 * FRAME),
            })
            .collect()
    }
}

fn percentile(values: &mut [u8], percent: usize) -> u8 {
    if values.is_empty() {
        return 0;
    }
    let n = (values.len() - 1) * percent / 100;
    *values.select_nth_unstable(n).1
}

/// Runs of `true` at least `QUIET_FRAMES` long. Two runs with a gap under 30 ms are one.
fn runs(flags: &[bool]) -> Vec<(usize, usize)> {
    let mut found: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < flags.len() {
        if !flags[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < flags.len() && flags[i] {
            i += 1;
        }
        match found.last_mut() {
            Some(last) if start - last.1 < 3 => last.1 = i,
            _ => found.push((start, i)),
        }
    }
    found.retain(|r| r.1 - r.0 >= QUIET_FRAMES);
    found
}

/// Loudness 0 to 100 of 160 samples (10 ms at 16 kHz): decibels of the average power, then
/// the demo's scale, so that -66 dB is 0 and full scale is 100.
pub fn loudness_of(samples: &[i16]) -> u8 {
    let total: f64 = samples
        .iter()
        .map(|&s| (f64::from(s) / 32768.0).powi(2))
        .sum();
    let decibels = 10.0 * (total / samples.len().max(1) as f64).max(1e-9).log10();
    (decibels * 1.5 + 100.0).clamp(0.0, 100.0) as u8
}

/// The highest point of 160 samples, 0 to 255. The square root makes quiet speech visible.
pub fn peak_of(samples: &[i16]) -> u8 {
    let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
    ((f64::from(peak) / 32768.0).sqrt() * 255.0).round() as u8
}

/// One level of a sound wave: the loudest of every `4^level` points.
pub fn wave_level(base: &[u8], level: u32) -> Vec<u8> {
    let step = 4usize.pow(level.min(10));
    base.chunks(step)
        .map(|c| c.iter().copied().max().unwrap_or(0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speech_like(pattern: &[(usize, u8)]) -> Vec<u8> {
        pattern
            .iter()
            .flat_map(|&(n, v)| std::iter::repeat_n(v, n))
            .collect()
    }

    #[test]
    fn finds_a_pause_and_ignores_a_breath() {
        // 10 s of talking, 0.6 s pause, 5 s of talking, 0.05 s dip, 5 s of talking.
        let l = speech_like(&[(1000, 70), (60, 8), (500, 72), (5, 10), (500, 70)]);
        let ears = Ears::new(l);
        assert_eq!(ears.quiet.len(), 1);
        let (a, b) = ears.quiet[0];
        assert!(
            (a as i64 - 1000).abs() <= 1 && (b as i64 - 1060).abs() <= 1,
            "{a} {b}"
        );
        assert!(ears.quiet_at(10.3).is_some() && ears.quiet_at(9.0).is_none());
    }

    #[test]
    fn music_at_one_level_is_unsure() {
        let ears = Ears::new(speech_like(&[(3000, 60)]));
        assert!(ears.is_level(10.0));
        assert!(ears.quiet.is_empty());
    }

    #[test]
    fn wave_levels_take_the_loudest() {
        let base = vec![1, 9, 3, 2, 7, 0, 0, 0, 4];
        assert_eq!(wave_level(&base, 1), vec![9, 7, 4]);
        assert_eq!(wave_level(&base, 0), base);
    }
}
