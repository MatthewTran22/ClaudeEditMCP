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
/// With a graphics card a part is shorter, so that what was asked for moves every 15 seconds or so.
const GPU_PART_SECONDS: f64 = 300.0;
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
            // One Whisper on the whole computer: another one running, here in another project or in a
            // second copy of the app, makes this one wait. Each takes about 0.8 GB and 5 GB of the card.
            let Some(slot) = crate::limits::try_whisper_slot() else {
                let state = self.lock();
                let _ = self.wake.wait_timeout(state, Duration::from_millis(1000));
                continue;
            };
            self.lock().words_running = Some(media.id);
            self.mark_jobs();
            let result = self.hear_part(&media, from, to);
            drop(slot);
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

    /// The next part to listen to, in seconds: inside the newest ask that is not all heard. Nothing is
    /// listened to that nobody asked for.
    fn pick_words(&self) -> Option<(Media, f64, f64)> {
        // Nothing to try while Whisper or its model is missing: that is shown as it is, not as a failure.
        if self.tools.whisper_missing().is_some() {
            return None;
        }
        let now = self.desk.now();
        let (asks, failed) = {
            let s = self.lock();
            (s.words_asks.clone(), s.words_failed.clone())
        };
        let size = part_size(self.lock().words_speed, self.tools.whisper_on_gpu());
        let mut done = Vec::new();
        let mut found = None;
        for ask in asks.iter().rev() {
            let Some(file) = now.project.media.iter().find(|m| m.id == ask.media) else {
                done.push(ask.id);
                continue;
            };
            let speech = now.library.speech.get(&file.id);
            if speech.is_some_and(|s| s.finished) || failed.contains_key(&file.id) {
                done.push(ask.id);
                continue;
            }
            if !file.kind.has_sound()
                || crate::work::is_library_sound(file, &now)
                || crate::work::is_short_sound(file)
            {
                done.push(ask.id);
                continue;
            }
            if !Path::new(&file.path).exists() {
                continue;
            }
            // Whisper needs the sound pass to be over: its numbers are what the words are checked with.
            if !(self.dir(file).join("audio16k.s16").exists()
                && self.dir(file).join("loud.bin").exists())
            {
                continue;
            }
            let length = file.kind.length()?.seconds();
            let heard: Vec<(f64, f64)> = speech
                .map(|s| {
                    s.heard
                        .iter()
                        .map(|h| (h.from.seconds(), h.to.seconds()))
                        .collect()
                })
                .unwrap_or_default();
            match next_part_in(&heard, ask.from.max(0.0), ask.to.min(length), size) {
                Some((from, to)) => {
                    found = Some((file.as_ref().clone(), from, to));
                    break;
                }
                None => done.push(ask.id),
            }
        }
        if !done.is_empty() {
            self.lock().words_asks.retain(|a| !done.contains(&a.id));
            self.changed.notify_all();
        }
        found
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
        // Only this part is read: the whole file is 1 GB for a stream of 8 hours.
        let raw = read_part(
            &dir.join("audio16k.s16"),
            (pad_from * 16_000.0) as u64 * 2,
            (pad_to * 16_000.0) as u64 * 2,
        )
        .map_err(|e| format!("Can't read the sound: {e}"))?;
        let (a, b) = (0, raw.len());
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
            .map(|mut c| {
                // Below normal priority: a game, a stream or this editor's own picture comes first.
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    c.creation_flags(0x0800_0000 | 0x0000_4000);
                }
                c
            })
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

/// The bytes from `from` to `to` of a file, cut short at its end.
fn read_part(path: &Path, from: u64, to: u64) -> std::io::Result<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path)?;
    let size = file.metadata()?.len();
    let (from, to) = (from.min(size), to.min(size));
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::with_capacity((to - from) as usize);
    file.take(to - from).read_to_end(&mut bytes)?;
    Ok(bytes)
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
        _ if gpu => GPU_PART_SECONDS,
        Some(speed) => (speed * PART_WORK_SECONDS).clamp(30.0, PART_SECONDS),
        None => 60.0,
    }
}

/// The next part to listen to inside `lo..hi`: from the first moment there that is not heard, up to `size`
/// long (a minute for the very first part of the ask, so that the first words come quickly). None when all
/// of it is heard.
pub fn next_part_in(heard: &[(f64, f64)], lo: f64, hi: f64, size: f64) -> Option<(f64, f64)> {
    let mut spans: Vec<(f64, f64)> = heard.to_vec();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut at = lo;
    let mut gap_end = hi;
    let mut any = false;
    for (a, b) in spans {
        if b <= at {
            continue;
        }
        if a > at + 0.05 {
            gap_end = gap_end.min(a);
            break;
        }
        any = true;
        at = b;
    }
    if at >= hi - 0.05 {
        return None;
    }
    let size = if any { size } else { size.min(FIRST_SECONDS) };
    let to = (at + size).min(gap_end);
    // Do not leave a sliver at the end of a gap.
    let to = if gap_end - to < 5.0 { gap_end } else { to };
    Some((at, to))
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
        assert_eq!(part_size(Some(0.5), true), GPU_PART_SECONDS);
        let args = cpu_args(20);
        assert!(args.windows(2).any(|w| w == ["-bs", "1"]));
        assert!(args.windows(2).any(|w| w == ["-t", "10"]));
        assert_eq!(cpu_args(2)[1], "4");
    }

    #[test]
    fn an_ask_listens_to_its_own_stretch_only_a_minute_first() {
        let first = next_part_in(&[], 1800.0, 3600.0, 300.0);
        assert_eq!(first, Some((1800.0, 1860.0)));
        let second = next_part_in(&[(1800.0, 1860.0)], 1800.0, 3600.0, 300.0);
        assert_eq!(second, Some((1860.0, 2160.0)));
        // A part never goes past the end of the ask.
        assert_eq!(
            next_part_in(&[(1800.0, 3500.0)], 1800.0, 3600.0, 300.0),
            Some((3500.0, 3600.0))
        );
        assert_eq!(next_part_in(&[(1700.0, 3600.0)], 1800.0, 3600.0, 300.0), None);
    }

    #[test]
    fn only_the_part_asked_for_is_read() {
        let path = std::env::temp_dir().join(format!("editor-read-part-{}", std::process::id()));
        std::fs::write(&path, (0u8..100).collect::<Vec<_>>()).unwrap();
        assert_eq!(read_part(&path, 10, 14).unwrap(), vec![10, 11, 12, 13]);
        // Past the end: cut short, not an error.
        assert_eq!(read_part(&path, 98, 500).unwrap(), vec![98, 99]);
        assert!(read_part(&path, 200, 300).unwrap().is_empty());
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn an_ask_skips_what_is_heard_and_stops_at_a_gap() {
        // Heard 0..100 and 200..300: the ask 0..300 has its hole at 100..200 and no more.
        let part = next_part_in(&[(0.0, 100.0), (200.0, 300.0)], 0.0, 300.0, 600.0);
        assert_eq!(part, Some((100.0, 200.0)));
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
