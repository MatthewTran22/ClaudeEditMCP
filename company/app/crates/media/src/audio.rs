//! Loudness and the limiter for the finished sound, and small sound file helpers.

use std::io::Write;

#[cfg(test)]
const RATE: f64 = 48_000.0;
/// What a finished video should measure, in LUFS.
pub const TARGET: f64 = -14.0;
/// Highest sample after limiting, about -1 dBFS.
pub const CEILING: f32 = 0.891;

/// Measures integrated loudness as in ITU-R BS.1770: K-weighting, 400 ms blocks, two gates.
/// Samples are fed one stereo pair at a time, so a long file never has to be in memory.
pub struct Meter {
    filters: [Filter; 2],
    sum: f64,
    count: usize,
    /// Mean square of every 100 ms.
    tenths: Vec<f64>,
}

impl Default for Meter {
    fn default() -> Self {
        Meter {
            filters: [Filter::default(), Filter::default()],
            sum: 0.0,
            count: 0,
            tenths: Vec::new(),
        }
    }
}

impl Meter {
    pub fn add(&mut self, left: f32, right: f32) {
        let (l, r) = (
            self.filters[0].step(f64::from(left)),
            self.filters[1].step(f64::from(right)),
        );
        self.sum += l * l + r * r;
        self.count += 1;
        if self.count == 4800 {
            self.tenths.push(self.sum / 4800.0);
            (self.sum, self.count) = (0.0, 0);
        }
    }

    /// None when there is less than 400 ms, or nothing above the silence gate.
    pub fn loudness(&self) -> Option<f64> {
        let lufs = |z: f64| -0.691 + 10.0 * z.max(1e-12).log10();
        let blocks: Vec<f64> = self
            .tenths
            .windows(4)
            .map(|w| w.iter().sum::<f64>() / 4.0)
            .collect();
        let loud: Vec<f64> = blocks
            .iter()
            .copied()
            .filter(|&z| lufs(z) > -70.0)
            .collect();
        if loud.is_empty() {
            return None;
        }
        let relative = lufs(loud.iter().sum::<f64>() / loud.len() as f64) - 10.0;
        let kept: Vec<f64> = loud.into_iter().filter(|&z| lufs(z) > relative).collect();
        if kept.is_empty() {
            return None;
        }
        Some(lufs(kept.iter().sum::<f64>() / kept.len() as f64))
    }
}

/// The K-weighting of BS.1770 for 48 kHz: a shelf and a high pass, as two biquads.
#[derive(Default)]
struct Filter {
    shelf: [f64; 4],
    pass: [f64; 4],
}

impl Filter {
    fn step(&mut self, x: f64) -> f64 {
        let y = biquad(
            &mut self.shelf,
            x,
            [1.53512485958697, -2.69169618940638, 1.19839281085285],
            [-1.69065929318241, 0.73248077421585],
        );
        biquad(
            &mut self.pass,
            y,
            [1.0, -2.0, 1.0],
            [-1.99004745483398, 0.99007225036621],
        )
    }
}

/// Direct form 1. `memory` holds the last two inputs and the last two outputs.
fn biquad(memory: &mut [f64; 4], x: f64, b: [f64; 3], a: [f64; 2]) -> f64 {
    let y = b[0] * x + b[1] * memory[0] + b[2] * memory[1] - a[0] * memory[2] - a[1] * memory[3];
    *memory = [x, memory[0], y, memory[2]];
    y
}

/// How far to turn the sound to reach the target. Silence is left alone.
pub fn gain_for(loudness: Option<f64>) -> f32 {
    match loudness {
        Some(l) if l > -60.0 => 10f64.powf((TARGET - l) / 20.0) as f32,
        _ => 1.0,
    }
}

/// Apply `gain` and then keep every sample under `CEILING` by turning down smoothly, 5 ms ahead.
/// `samples` is stereo pairs, all of them in memory.
pub const LOOKAHEAD: usize = 240;

pub fn limit(samples: &mut [f32], gain: f32) {
    let n = samples.len() / 2;
    let need: Vec<f32> = (0..n)
        .map(|i| {
            let peak = (samples[i * 2] * gain)
                .abs()
                .max((samples[i * 2 + 1] * gain).abs());
            if peak > CEILING { CEILING / peak } else { 1.0 }
        })
        .collect();
    // Lowest need within 5 ms either way, then averaged over 5 ms: smooth, and never above the need.
    let lowest = sliding_min(&need, LOOKAHEAD);
    let smooth = moving_average(&lowest, LOOKAHEAD / 2);
    for i in 0..n {
        samples[i * 2] *= gain * smooth[i];
        samples[i * 2 + 1] *= gain * smooth[i];
    }
}

/// The lowest value from `reach` before to `reach` after each place.
fn sliding_min(values: &[f32], reach: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(values.len());
    let mut queue: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
    let mut next = 0;
    for i in 0..values.len() {
        let upto = (i + reach + 1).min(values.len());
        while next < upto {
            while queue.back().is_some_and(|&b| values[b] >= values[next]) {
                queue.pop_back();
            }
            queue.push_back(next);
            next += 1;
        }
        while queue.front().is_some_and(|&f| f + reach < i) {
            queue.pop_front();
        }
        out.push(queue.front().map_or(1.0, |&f| values[f]));
    }
    out
}

fn moving_average(values: &[f32], reach: usize) -> Vec<f32> {
    let mut sums = vec![0.0f64; values.len() + 1];
    for (i, v) in values.iter().enumerate() {
        sums[i + 1] = sums[i] + f64::from(*v);
    }
    (0..values.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(reach), (i + reach + 1).min(values.len()));
            ((sums[b] - sums[a]) / (b - a) as f64) as f32
        })
        .collect()
}

/// A whole WAV file in memory: 16 kHz, mono, 16 bit. Whisper reads these.
pub fn wav_16k(samples: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() + 44);
    let size = samples.len() as u32;
    let _ = out.write_all(b"RIFF");
    let _ = out.write_all(&(36 + size).to_le_bytes());
    let _ = out.write_all(b"WAVEfmt ");
    let _ = out.write_all(&16u32.to_le_bytes());
    let _ = out.write_all(&[1, 0, 1, 0]);
    let _ = out.write_all(&16_000u32.to_le_bytes());
    let _ = out.write_all(&32_000u32.to_le_bytes());
    let _ = out.write_all(&[2, 0, 16, 0]);
    let _ = out.write_all(b"data");
    let _ = out.write_all(&size.to_le_bytes());
    out.extend_from_slice(samples);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(seconds: f64, amplitude: f32) -> Vec<f32> {
        (0..(seconds * RATE) as usize)
            .flat_map(|i| {
                let v = amplitude
                    * (i as f32 * 2.0 * std::f32::consts::PI * 1000.0 / RATE as f32).sin();
                [v, v]
            })
            .collect()
    }

    fn measure(samples: &[f32]) -> Option<f64> {
        let mut meter = Meter::default();
        samples
            .as_chunks::<2>()
            .0
            .iter()
            .for_each(|p| meter.add(p[0], p[1]));
        meter.loudness()
    }

    #[test]
    fn a_full_scale_1k_sine_in_both_channels_reads_about_zero() {
        // BS.1770: a 0 dBFS sine in one channel is -3.01 LUFS; in both it is 3 dB more.
        let l = measure(&sine(5.0, 1.0)).unwrap_or(-99.0);
        assert!((l - 0.0).abs() < 0.3, "{l}");
    }

    #[test]
    fn gain_reaches_the_target_without_clipping() {
        let mut loud_and_quiet = sine(3.0, 0.05);
        loud_and_quiet.extend(sine(1.0, 0.9));
        loud_and_quiet.extend(sine(3.0, 0.05));
        let gain = gain_for(measure(&loud_and_quiet));
        limit(&mut loud_and_quiet, gain);
        let peak = loud_and_quiet.iter().fold(0.0f32, |p, s| p.max(s.abs()));
        assert!(peak <= CEILING + 1e-4, "{peak}");
    }

    #[test]
    fn limiter_leaves_quiet_sound_just_gained() {
        let mut s = sine(1.0, 0.1);
        limit(&mut s, 2.0);
        let peak = s.iter().fold(0.0f32, |p, v| p.max(v.abs()));
        assert!((peak - 0.2).abs() < 0.001);
    }

    #[test]
    fn silence_is_not_boosted() {
        assert_eq!(gain_for(measure(&vec![0.0; 96_000 * 2])), 1.0);
    }
}
