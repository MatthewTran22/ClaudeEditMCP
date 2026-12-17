//! The one Whisper thread: words for the part under the playhead first, then the rest.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use editor_core::{HeardPart, Media, MediaId, Speech, Ticks};

use crate::audio::wav_16k;
use crate::cache::{temp_name, write_whole};
use crate::words;
use crate::work::Shared;

/// The first part is short, so the words under the playhead come quickly. The rest is in big parts.
const FIRST_SECONDS: f64 = 60.0;
const PART_SECONDS: f64 = 600.0;
/// A part should take about this long to write down, so the percentage moves every minute or so.
const PART_WORK_SECONDS: f64 = 60.0;
/// Sound heard on each side of a part and then thrown away, so words at the edge are whole.
const PAD: f64 = 2.0;

impl Shared {
    pub fn whisper_thread(self: &Arc<Self>) {
        while !self.stopping() {
            let next = if self.paused.load(std::sync::atomic::Ordering::SeqCst) {
                None
            } else {
                self.pick_words()
            };
            let Some((media, from, to)) = next else {
                let state = self.lock();
                let _ = self.wake.wait_timeout(state, Duration::from_millis(1000));
                continue;
            };
            self.lock().words_running = Some(media.id);
            self.mark_jobs();
            let result = self.hear_part(&media, from, to);
            let mut state = self.lock();
            state.words_running = None;
            if let Err(message) = result
                && !self.stopping()
            {
                state.words_failed.insert(media.id, message);
            }
            state.dirty_media.insert(media.id);
            state.dirty_jobs = true;
            drop(state);
            self.changed.notify_all();
        }
    }

    /// The next part of the next file to listen to, in seconds.
    fn pick_words(&self) -> Option<(Media, f64, f64)> {
        // Nothing to try while Whisper or its model is missing: that is shown as it is, not as a failure.
        if self.tools.whisper_missing().is_some() {
            return None;
        }
        let now = self.desk.now();
        let focus = self.focus(&now.project);
        let (wanted, failed) = {
            let s = self.lock();
            (s.wanted_words, s.words_failed.clone())
        };
        let mut media: Vec<&Media> = now
            .project
            .media
            .iter()
            .map(|m| m.as_ref())
            .filter(|m| {
                m.kind.has_sound() && Path::new(&m.path).exists() && !failed.contains_key(&m.id)
            })
            .filter(|m| !now.library.speech.get(&m.id).is_some_and(|s| s.finished))
            .filter(|m| !crate::work::is_library_sound(m, &now) && !crate::work::is_short_sound(m))
            // Whisper needs the sound pass to be over: its numbers are what the words are checked with.
            .filter(|m| {
                self.dir(m).join("audio16k.s16").exists() && self.dir(m).join("loud.bin").exists()
            })
            .collect();
        media.sort_by_key(|m| (wanted.is_none_or(|w| w.0 != m.id), focus.rank(m.id), m.id));
        let file = *media.first()?;
        let length = file.kind.length()?.seconds();
        let heard: Vec<(f64, f64)> = now
            .library
            .speech
            .get(&file.id)
            .map(|s| {
                s.heard
                    .iter()
                    .map(|h| (h.from.seconds(), h.to.seconds()))
                    .collect()
            })
            .unwrap_or_default();
        let target = match (wanted, focus.playhead) {
            (Some((m, from, _)), _) if m == file.id => from,
            (_, Some((m, at))) if m == file.id => at.seconds(),
            _ => 0.0,
        };
        let size = part_size(self.lock().words_speed, self.tools.whisper_on_gpu());
        let (from, to) = next_part(&heard, length, target, size)?;
        Some((file.clone(), from, to))
    }

    fn hear_part(&self, media: &Media, from: f64, to: f64) -> Result<(), String> {
        let dir = self.dir(media);
        let ears = self
            .ears(media)
            .ok_or("The sound of this file has not been looked at yet.")?;
        if let Some(message) = self.tools.whisper_missing() {
            return Err(message);
        }
        let model = self.tools.whisper_model();
        let length = media.kind.length().map_or(0.0, |l| l.seconds());
        // Whisper hears a little more on each side, and only the words that start inside the part are kept.
        let (pad_from, pad_to) = ((from - PAD).max(0.0), (to + PAD).min(length));
        let raw = std::fs::read(dir.join("audio16k.s16"))
            .map_err(|e| format!("Can't read the sound: {e}"))?;
        let (a, b) = (
            ((pad_from * 16_000.0) as usize * 2).min(raw.len()),
            ((pad_to * 16_000.0) as usize * 2).min(raw.len()),
        );
        std::fs::create_dir_all(dir.join("words")).map_err(|e| e.to_string())?;
        let wav = temp_name(&dir.join("words").join("part.wav"));
        std::fs::write(&wav, wav_16k(&raw[a..b]))
            .map_err(|e| format!("Can't write the sound for Whisper: {e}"))?;
        let prefix = temp_name(&dir.join("words").join("heard"));
        let mut command = std::process::Command::new(self.tools.whisper_cli());
        command.current_dir(&self.tools.whisper);
        command.args(self.whisper_speed_args());
        command.arg("-m").arg(&model).args([
            "-dtw",
            "large.v3.turbo",
            "-nfa",
            "-ojf",
            "-np",
            "-l",
            "auto",
        ]);
        // Showing it well written speech makes it use punctuation, which tells us where a sentence ends.
        command.args([
            "--carry-initial-prompt",
            "--prompt",
            "Hello, everyone! Welcome back to the stream. Are you ready? Okay, let's go.",
        ]);
        command.arg("-of").arg(&prefix).arg("-f").arg(&wav);
        // No --vad: with it these times were off by seconds.
        let started = std::time::Instant::now();
        let result = crate::tools::quiet_command(command)
            .and_then(|c| self.procs.run_ok(c).map_err(|e| e.message));
        if result.is_ok() {
            let speed = (pad_to - pad_from) / started.elapsed().as_secs_f64().max(0.1);
            self.lock().words_speed = Some(speed);
        }
        let _ = std::fs::remove_file(&wav);
        result?;
        let json_file = prefix.with_file_name(format!(
            "{}.json",
            prefix
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default()
        ));
        let json = std::fs::read(&json_file).map_err(|e| format!("Whisper wrote no words: {e}"));
        let _ = std::fs::remove_file(&json_file);
        let mut heard = words::parse(&json?)?;
        for w in &mut heard {
            w.start += pad_from;
            w.end += pad_from;
        }
        let known = self.lock().delays.get(&media.id).copied().or_else(|| {
            std::fs::read_to_string(dir.join("delay.txt"))
                .ok()
                .and_then(|t| t.trim().parse().ok())
        });
        let fixed = words::correct(&heard, &ears, from, to, known);
        if let Some(delay) = fixed.delay {
            self.lock().delays.insert(media.id, delay);
            // A failure here only means the next start measures again.
            let _ = write_whole(&dir.join("delay.txt"), delay.to_string().as_bytes());
        }
        let now = self.desk.now();
        let before: Vec<(f64, f64)> = now
            .library
            .speech
            .get(&media.id)
            .map(|s| {
                s.heard
                    .iter()
                    .map(|h| (h.from.seconds(), h.to.seconds()))
                    .collect()
            })
            .unwrap_or_default();
        let first_part = before.is_empty();
        let finished = next_part(
            &[before, vec![(from, to)]].concat(),
            length,
            0.0,
            PART_SECONDS,
        )
        .is_none();
        let part = HeardPart {
            span: words::span_of(from, to),
            words: fixed.words,
            quiet: ears.quiet_spans(from, to),
            finished,
        };
        // The loudness of the whole file goes in with the first part, and stays.
        self.desk
            .heard(media.id, part, first_part.then(|| ears.loudness.clone()));
        Ok(())
    }

    /// Without a graphics card Whisper has to use the processor only, and the defaults (4 threads, 5
    /// candidates for each word) made a 10 minute part take over 14 minutes. Fewer candidates and more
    /// threads make it several times faster, a little less careful.
    fn whisper_speed_args(&self) -> Vec<String> {
        if self.tools.whisper_on_gpu() {
            return Vec::new();
        }
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        cpu_args(cores)
    }

    /// Whether the words of a stretch are there.
    pub fn words_ready(&self, media: MediaId, from: Ticks, to: Ticks) -> bool {
        let now = self.desk.now();
        let Some(speech) = now.library.speech.get(&media) else {
            return false;
        };
        speech.finished || covered(speech, from.seconds(), to.seconds())
    }
}

fn covered(speech: &Speech, from: f64, to: f64) -> bool {
    let mut spans: Vec<(f64, f64)> = speech
        .heard
        .iter()
        .map(|h| (h.from.seconds(), h.to.seconds()))
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut at = from;
    for (a, b) in spans {
        if a <= at + 0.05 && b > at {
            at = b;
        }
    }
    at >= to - 0.05
}

/// Arguments that make Whisper faster on the processor alone. Half the cores are used, since the
/// editor and ffmpeg need the rest.
fn cpu_args(cores: usize) -> Vec<String> {
    let threads = (cores / 2).clamp(4, 12);
    ["-t", &threads.to_string(), "-bs", "1", "-bo", "1"]
        .map(String::from)
        .to_vec()
}

/// How long a part is: ten minutes with a graphics card; on the processor as much as takes about a
/// minute to write down, from the speed of the last part, so the percentage keeps moving.
fn part_size(speed: Option<f64>, gpu: bool) -> f64 {
    match speed {
        _ if gpu => PART_SECONDS,
        Some(speed) => (speed * PART_WORK_SECONDS).clamp(30.0, PART_SECONDS),
        None => 60.0,
    }
}

/// The next stretch to listen to, given what is heard. From `target` on if that is not heard, else
/// the nearest part not heard. None when all is heard. `size` is the length of a part after the first.
pub fn next_part(heard: &[(f64, f64)], length: f64, target: f64, size: f64) -> Option<(f64, f64)> {
    let mut spans: Vec<(f64, f64)> = heard.to_vec();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut gaps: Vec<(f64, f64)> = Vec::new();
    let mut at = 0.0;
    for (a, b) in spans {
        if a > at + 0.05 {
            gaps.push((at, a));
        }
        at = at.max(b);
    }
    if at < length - 0.05 {
        gaps.push((at, length));
    }
    let size = if heard.is_empty() {
        FIRST_SECONDS
    } else {
        size
    };
    let target = target.clamp(0.0, length);
    // The gap that holds the target; else the first gap after it; else the first of all.
    let gap = gaps
        .iter()
        .find(|g| g.0 <= target && target < g.1)
        .or_else(|| gaps.iter().find(|g| g.0 >= target))
        .or(gaps.first())?;
    let from = if gap.0 <= target && target < gap.1 {
        target
    } else {
        gap.0
    };
    let to = (from + size).min(gap.1);
    // Do not leave a sliver at the end of a gap.
    let to = if gap.1 - to < 5.0 { gap.1 } else { to };
    Some((from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_a_minute_at_the_playhead_then_ten_minutes() {
        let first = next_part(&[], 9000.0, 3600.0, PART_SECONDS);
        assert_eq!(first, Some((3600.0, 3660.0)));
        let second = next_part(&[(3600.0, 3660.0)], 9000.0, 3660.0, PART_SECONDS);
        assert_eq!(second, Some((3660.0, 4260.0)));
    }

    #[test]
    fn goes_back_to_the_start_when_the_end_is_heard() {
        let part = next_part(&[(100.0, 200.0)], 200.0, 150.0, PART_SECONDS);
        assert_eq!(part, Some((0.0, 100.0)));
        assert_eq!(next_part(&[(0.0, 200.0)], 200.0, 0.0, PART_SECONDS), None);
    }

    #[test]
    fn no_sliver_is_left() {
        assert_eq!(
            next_part(&[(0.0, 10.0)], 612.0, 10.0, PART_SECONDS),
            Some((10.0, 612.0))
        );
    }

    #[test]
    fn without_a_graphics_card_parts_are_short_and_the_search_is_narrow() {
        // Measured here: 10 minutes took over 14 minutes with the defaults and showed 0% all the time.
        assert_eq!(part_size(None, false), 60.0);
        assert_eq!(part_size(Some(0.5), false), 30.0);
        assert_eq!(part_size(Some(2.0), false), 120.0);
        assert_eq!(part_size(Some(500.0), false), PART_SECONDS);
        assert_eq!(part_size(Some(0.5), true), PART_SECONDS);
        let args = cpu_args(20);
        assert!(args.windows(2).any(|w| w == ["-bs", "1"]));
        assert!(args.windows(2).any(|w| w == ["-t", "10"]));
        assert_eq!(cpu_args(2)[1], "4");
    }

    #[test]
    fn short_parts_follow_each_other_to_the_end() {
        let mut heard = vec![(0.0, 60.0)];
        let mut steps = 0;
        while let Some((from, to)) = next_part(&heard, 600.0, 0.0, 120.0) {
            assert!(to - from <= 125.0);
            heard.push((from, to));
            steps += 1;
        }
        assert_eq!(steps, 5);
    }
}
