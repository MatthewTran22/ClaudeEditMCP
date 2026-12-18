//! Mixes everything that can be heard on a timeline.
//!
//! The one rule that shapes this file: the value of sample number `n` of the timeline depends only on
//! `n`, the project and the files. Nothing is carried from one call to the next, so the preview can ask
//! for any stretch in any pieces, and export gets the very same sound.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use editor_core::layout::{PlacedClip, PlacedItem, runs_on};
use editor_core::{
    Frames, LaneKind, Layout, Library, MediaId, MediaKind, Project, Rate, Source, Speech, Ticks,
    Timeline, What,
};

/// Where the mixer gets its sound. The media crate answers from its cache, a test from a list.
pub trait SoundFiles {
    /// 48 kHz stereo, left and right taking turns, starting at `from`. None when it is not ready yet.
    /// Past the end of a file it is filled with silence.
    fn read(&self, media: MediaId, from: Ticks, samples: usize) -> Option<Vec<f32>>;
}

pub const SAMPLE_RATE: i64 = 48_000;
/// One sample of 48 kHz sound is this many ticks.
const TICKS_PER_SAMPLE: i64 = 14_700;

/// A join that is not seamless gets this much fade on both sides, so that it cannot click.
const JOIN_FADE: i64 = SAMPLE_RATE * 30 / 1000;
/// How long talking takes to go down or up around a sound.
const DUCK_RAMP: i64 = SAMPLE_RATE / 10;
/// Talking counts as going on this long before and after each word, so gaps between words do not let go.
const TALK_PAD: i64 = SAMPLE_RATE * 15 / 100;
/// Sound that leads its picture may lead by this much at most.
const MOST_EARLY: i64 = SAMPLE_RATE * 5;
/// Sound for the loudness of a clip is measured over this much of its start.
const MEASURE_SECONDS: i64 = 6;
/// What `even_loudness` aims at, as the level of the louder parts (about -20 dB).
const TARGET_LEVEL: f32 = 0.1;

// Stretching for speed: grains of two hops, overlapping by half, joined with a Hann window.
const HOP: i64 = 960;
/// How far a grain may slide to line up with the one before it.
const SLIDE: i64 = 360;

/// The finished sound from one frame on: `samples` pairs of left and right.
///
/// The same stretch always gives the same sound, however it is divided over calls: gains and fades are
/// worked out from places on the timeline, never carried over from the call before. (Calls start at
/// frames, so two calls fit together when the first has as many samples as lie between the frames.)
/// Use `samples_between` for that count.
pub fn mix(
    project: &Project,
    library: &Library,
    t: &Timeline,
    layout: &Layout,
    files: &dyn SoundFiles,
    from: Frames,
    samples: usize,
) -> Vec<f32> {
    let mut out = vec![0.0f32; samples * 2];
    let first = sample_at(from, t.rate);
    let last = first + samples as i64;
    let plan = Plan {
        project,
        library,
        t,
        layout,
        files,
        first,
        last,
    };

    let ducking = Ducking::new(&plan);
    for voice in plan.voices() {
        let (a, b) = (voice.begin.max(first), voice.end.min(last));
        if a >= b {
            continue;
        }
        let Some(heard) = voice.render(files, a, b) else {
            continue;
        };
        for (i, n) in (a..b).enumerate() {
            let at = (n - first) as usize;
            let gain = voice.gain_at(n) * ducking.gain(&voice, at);
            out[at * 2] += heard[i * 2] * gain;
            out[at * 2 + 1] += heard[i * 2 + 1] * gain;
        }
    }

    let master = f32::from(t.volume) / 100.0;
    for v in out.iter_mut() {
        *v = soft_limit(*v * master);
    }
    out
}

/// How many samples lie between two frames: the length to ask for to go from one to the other.
pub fn samples_between(a: Frames, b: Frames, rate: Rate) -> usize {
    (sample_at(b, rate) - sample_at(a, rate)).max(0) as usize
}

/// The sample where a frame starts. Rounded the same way every time, so frames never drift.
pub fn sample_at(frame: Frames, rate: Rate) -> i64 {
    let top = i128::from(frame.0) * i128::from(SAMPLE_RATE) * i128::from(rate.seconds);
    let bottom = i128::from(rate.frames);
    (top + bottom / 2).div_euclid(bottom) as i64
}

fn samples_of(ticks: Ticks) -> i64 {
    ticks.0.div_euclid(TICKS_PER_SAMPLE)
}

/// Loud peaks are bent, not cut off, so a clip that is too loud sounds firm and not broken.
fn soft_limit(x: f32) -> f32 {
    const KNEE: f32 = 0.8;
    let size = x.abs();
    if size <= KNEE {
        return x;
    }
    x.signum() * (KNEE + (1.0 - KNEE) * ((size - KNEE) / (1.0 - KNEE)).tanh())
}

// ---- What there is to hear ----

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Talking, or at least a picture's own sound. Turned down under a sound that asks for it.
    Speech,
    /// Music or an effect. Turned down while there is talking, if it asks.
    Extra { under_talk: f32 },
}

/// One file played into the timeline over a stretch.
struct Voice {
    media: MediaId,
    kind: Kind,
    /// The sample where footage sample `start` plays. Sound that leads its picture begins before this.
    anchor: i64,
    start: i64,
    speed: u32,
    begin: i64,
    end: i64,
    gain: f32,
    fade_in: i64,
    fade_out: i64,
}

struct Plan<'a> {
    project: &'a Project,
    library: &'a Library,
    t: &'a Timeline,
    layout: &'a Layout,
    files: &'a dyn SoundFiles,
    first: i64,
    last: i64,
}

impl Plan<'_> {
    fn voices(&self) -> Vec<Voice> {
        let mut all = self.main_voices();
        all.extend(self.item_voices());
        all
    }

    fn lane_gain(&self, lane: LaneKind) -> Option<f32> {
        let lane = self.t.lane(lane);
        (!lane.muted).then(|| f32::from(lane.volume) / 100.0)
    }

    fn main_voices(&self) -> Vec<Voice> {
        let Some(lane) = self.lane_gain(LaneKind::Main) else {
            return Vec::new();
        };
        let rate = self.t.rate;
        let clips = &self.layout.clips;
        // Clips that end before the window do not matter. Those that start long after it do not either.
        let mut voices = Vec::new();
        let mut i = clips.partition_point(|c| sample_at(c.to, rate) <= self.first - JOIN_FADE);
        while i < clips.len() && sample_at(clips[i].from, rate) - MOST_EARLY < self.last {
            if let Some(voice) = self.clip_voice(i, lane) {
                voices.push(voice);
            }
            i += 1;
        }
        voices
    }

    fn clip_voice(&self, i: usize, lane: f32) -> Option<Voice> {
        let rate = self.t.rate;
        let placed = self.layout.clips[i];
        let clip = &self.t.main[placed.index];
        let Source::Media(media) = clip.source else {
            return None;
        };
        if clip.muted || !self.project.media(media)?.kind.has_sound() {
            return None;
        }
        let anchor = sample_at(placed.from, rate);
        let end = sample_at(placed.to, rate);
        // Is it a joint that someone could hear?
        let joins = |other: &PlacedClip, before: bool| -> bool {
            let touching = if before {
                other.to == placed.from
            } else {
                other.from == placed.to
            };
            touching && !seamless(self.t, other, &placed, before)
        };
        let join_before = i > 0 && joins(&self.layout.clips[i - 1], true);
        let next = self.layout.clips.get(i + 1);
        let join_after = next.is_some_and(|n| joins(n, false));

        // Sound that leads: it starts under the end of the clip before, which fades out across it.
        let early = if join_before {
            (anchor - sample_at(placed.from - clip.sound_early, rate)).clamp(0, MOST_EARLY)
        } else {
            0
        };
        let mut fade_in = samples_of_frames(clip.fade_in, rate);
        let mut fade_out = samples_of_frames(clip.fade_out, rate);
        if join_before {
            fade_in = fade_in.max(JOIN_FADE);
        }
        if join_after {
            fade_out = fade_out.max(JOIN_FADE);
            if let Some(next_clip) = next.map(|n| &self.t.main[n.index]) {
                let lead = sample_at(next.map_or(placed.to, |n| n.from), rate)
                    - sample_at(
                        next.map_or(placed.to, |n| n.from) - next_clip.sound_early,
                        rate,
                    );
                fade_out = fade_out.max(lead.clamp(0, MOST_EARLY));
            }
        }
        let level = if self.t.even_loudness {
            self.level_gain(i, media)
        } else {
            1.0
        };
        Some(Voice {
            media,
            kind: Kind::Speech,
            anchor,
            start: samples_of(clip.start),
            speed: clip.speed_percent.max(1),
            begin: anchor - early,
            end,
            gain: lane * f32::from(clip.volume) / 100.0 * level,
            fade_in,
            fade_out,
        })
    }

    /// How much a clip must be turned to sound as loud as the others. A run of clips that continue
    /// each other all get the gain of its first, or the level would jump where they meet.
    fn level_gain(&self, i: usize, media: MediaId) -> f32 {
        let rate = self.t.rate;
        let mut head = i;
        while head > 0 && i - head < 200 {
            let (a, b) = (&self.layout.clips[head - 1], &self.layout.clips[head]);
            if a.to != b.from || !runs_on(&self.t.main[a.index], &self.t.main[b.index], rate) {
                break;
            }
            head -= 1;
        }
        let clip = &self.t.main[self.layout.clips[head].index];
        let Some(file) = self.project.media(media) else {
            return 1.0;
        };
        let start = samples_of(clip.start);
        let wanted = (samples_of(clip.end(rate)) - start).clamp(0, MEASURE_SECONDS * SAMPLE_RATE);
        measured_gain(self.files, file.id, &file.fingerprint, start, wanted)
    }

    fn item_voices(&self) -> Vec<Voice> {
        let rate = self.t.rate;
        let mut voices = Vec::new();
        for placed in &self.layout.items {
            let (from, to) = (sample_at(placed.from, rate), sample_at(placed.to, rate));
            if to <= self.first - DUCK_RAMP || from >= self.last + DUCK_RAMP {
                continue;
            }
            if let Some(voice) = self.item_voice(placed, from, to) {
                voices.push(voice);
            }
        }
        voices
    }

    fn item_voice(&self, placed: &PlacedItem, from: i64, to: i64) -> Option<Voice> {
        let rate = self.t.rate;
        let item = &self.t.items[placed.index];
        match &item.what {
            What::Sound {
                media,
                from: at,
                volume,
                fade_in,
                fade_out,
                under_talk_percent,
                ..
            } => {
                let lane = self.lane_gain(item.lane)?;
                self.project.media(*media)?;
                Some(Voice {
                    media: *media,
                    kind: Kind::Extra {
                        under_talk: f32::from(*under_talk_percent) / 100.0,
                    },
                    anchor: from,
                    start: samples_of(*at),
                    speed: 100,
                    begin: from,
                    end: to,
                    gain: lane * f32::from(*volume) / 100.0,
                    fade_in: samples_of_frames(*fade_in, rate),
                    fade_out: samples_of_frames(*fade_out, rate),
                })
            }
            What::Picture {
                media,
                from: at,
                volume,
                enter,
                leave,
                ..
            } => {
                let lane = self.lane_gain(item.lane)?;
                if self.t.lane(item.lane).hidden
                    || !matches!(
                        self.project.media(*media)?.kind,
                        MediaKind::Video {
                            has_sound: true,
                            ..
                        }
                    )
                {
                    return None;
                }
                let ramp = |m: &editor_core::Motion| match m.kind {
                    editor_core::MotionKind::Fade => samples_of_frames(m.length, rate),
                    _ => SAMPLE_RATE / 200,
                };
                Some(Voice {
                    media: *media,
                    kind: Kind::Speech,
                    anchor: from,
                    start: samples_of(*at),
                    speed: 100,
                    begin: from,
                    end: to,
                    gain: lane * f32::from(*volume) / 100.0,
                    fade_in: ramp(enter),
                    fade_out: ramp(leave),
                })
            }
            _ => None,
        }
    }
}

/// Two neighbours sound like one if the footage goes on without a gap.
fn seamless(t: &Timeline, other: &PlacedClip, this: &PlacedClip, other_is_before: bool) -> bool {
    let (a, b) = if other_is_before {
        (other, this)
    } else {
        (this, other)
    };
    runs_on(&t.main[a.index], &t.main[b.index], t.rate)
}

fn samples_of_frames(frames: Frames, rate: Rate) -> i64 {
    sample_at(frames, rate).max(0)
}

impl Voice {
    /// Fades in and out, at one place on the timeline.
    fn gain_at(&self, n: i64) -> f32 {
        let mut g = self.gain;
        if self.fade_in > 0 {
            g *= (((n - self.begin) as f32 + 0.5) / self.fade_in as f32).min(1.0);
        }
        if self.fade_out > 0 {
            g *= (((self.end - n) as f32 - 0.5) / self.fade_out as f32).min(1.0);
        }
        g
    }

    /// The footage sample that plays at timeline sample `n`.
    fn footage_at(&self, n: i64) -> i64 {
        self.start + ((n - self.anchor) * i64::from(self.speed)).div_euclid(100)
    }

    /// Stereo sound for samples `a` to `b` of the timeline, without gains. None if the file is not ready.
    fn render(&self, files: &dyn SoundFiles, a: i64, b: i64) -> Option<Vec<f32>> {
        let count = (b - a) as usize;
        if self.speed == 100 {
            return fetch(files, self.media, self.footage_at(a), count);
        }
        stretch(
            files,
            self.media,
            self.start,
            self.speed,
            a - self.anchor,
            count,
        )
    }
}

/// Stereo samples of a file from a sample number, zeros before its start. None if not ready.
fn fetch(files: &dyn SoundFiles, media: MediaId, from: i64, count: usize) -> Option<Vec<f32>> {
    if count == 0 {
        return Some(Vec::new());
    }
    let missing = (-from).clamp(0, count as i64) as usize;
    let mut out = vec![0.0; missing * 2];
    let rest = count - missing;
    if rest > 0 {
        let got = files.read(media, Ticks(from.max(0) * TICKS_PER_SAMPLE), rest)?;
        out.extend_from_slice(&got);
        out.resize(count * 2, 0.0);
    }
    Some(out)
}

// ---- Speed, with the pitch kept ----

/// Footage played at `speed` percent, samples `rel` to `rel + count` after its start, by overlapping
/// small grains of the original. Each grain is placed from its own number alone, so the answer does not
/// depend on how the stretch was asked for.
fn stretch(
    files: &dyn SoundFiles,
    media: MediaId,
    start: i64,
    speed: u32,
    rel: i64,
    count: usize,
) -> Option<Vec<f32>> {
    let speed = i64::from(speed);
    // Where grain `k` would start in the footage: its middle sits where the output's middle does.
    let nominal = |k: i64| start + ((k * HOP + HOP) * speed).div_euclid(100) - HOP;
    let first = rel.div_euclid(HOP) - 1;
    let last = (rel + count as i64 - 1).div_euclid(HOP);

    let low = nominal(first - 1).min(nominal(first)) - SLIDE - HOP;
    let high = nominal(last).max(nominal(last - 1)) + 2 * HOP + SLIDE + HOP;
    let data = fetch(files, media, low, (high - low) as usize)?;
    let mono = |at: i64| -> f32 {
        let i = (at - low) as usize;
        (data[i * 2] + data[i * 2 + 1]) * 0.5
    };

    let mut out = vec![0.0f32; count * 2];
    for k in first..=last {
        // Slide the grain so that its start lines up with where the grain before would have gone on.
        let want = nominal(k - 1) + HOP;
        let mut best = (f32::MIN, 0i64);
        let mut d = -SLIDE;
        while d <= SLIDE {
            let (mut dot, mut energy) = (0.0f32, 1e-6f32);
            for i in (0..HOP).step_by(8) {
                let c = mono(nominal(k) + d + i);
                dot += mono(want + i) * c;
                energy += c * c;
            }
            let score = dot / energy.sqrt();
            if score > best.0 {
                best = (score, d);
            }
            d += 2;
        }
        let place = nominal(k) + best.1;
        for i in 0..2 * HOP {
            let r = k * HOP + i;
            if r < rel || r >= rel + count as i64 {
                continue;
            }
            let window = 0.5 - 0.5 * (std::f32::consts::PI * i as f32 / HOP as f32).cos();
            let (o, s) = (((r - rel) * 2) as usize, ((place + i - low) * 2) as usize);
            out[o] += window * data[s];
            out[o + 1] += window * data[s + 1];
        }
    }
    Some(out)
}

// ---- Loudness of a clip ----

/// Gains already measured, by (media fingerprint, from, to).
type GainMemory = Mutex<HashMap<(String, i64, i64), f32>>;

fn loudness_memory() -> &'static GainMemory {
    static MEMORY: OnceLock<GainMemory> = OnceLock::new();
    MEMORY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The gain that brings the louder parts of this stretch of a file to the target. It is measured once
/// per stretch and file (the fingerprint says if the file changed), so every call agrees.
fn measured_gain(
    files: &dyn SoundFiles,
    media: MediaId,
    fingerprint: &str,
    start: i64,
    count: i64,
) -> f32 {
    let key = (fingerprint.to_string(), start, count);
    // A poisoned lock is taken anyway: the map only holds finished numbers.
    let mut memory = loudness_memory().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(gain) = memory.get(&key) {
        return *gain;
    }
    if count < SAMPLE_RATE / 10 {
        return 1.0;
    }
    let Some(heard) = fetch(files, media, start, count as usize) else {
        return 1.0;
    };
    let (mut sum, mut blocks) = (0.0f64, 0u32);
    for block in heard.chunks(960 * 2) {
        let power = block
            .iter()
            .map(|v| f64::from(*v) * f64::from(*v))
            .sum::<f64>()
            / block.len() as f64;
        // Anything under -50 dB is the room, not the talking.
        if power > 1e-5 {
            sum += power;
            blocks += 1;
        }
    }
    let gain = if blocks == 0 {
        1.0
    } else {
        (TARGET_LEVEL / (sum / f64::from(blocks)).sqrt() as f32).clamp(0.35, 3.0)
    };
    if memory.len() > 4096 {
        memory.clear();
    }
    memory.insert(key, gain);
    gain
}

// ---- Turning sound down under sound, and sound down under talking ----

/// The two curves of this stretch, worked out only if something asks for them.
struct Ducking {
    /// What to multiply talking by, at each sample of the window.
    talk: Option<Vec<f32>>,
    /// 0 to 1: how much talking there is at each sample. For sounds that give way to talking.
    talking: Option<Vec<f32>>,
}

impl Ducking {
    fn new(plan: &Plan) -> Ducking {
        let rate = plan.t.rate;
        let length = (plan.last - plan.first) as usize;
        let (mut talk, mut talking) = (None, None);
        for placed in &plan.layout.items {
            let (from, to) = (sample_at(placed.from, rate), sample_at(placed.to, rate));
            let item = &plan.t.items[placed.index];
            let What::Sound {
                talk_percent,
                under_talk_percent,
                ..
            } = &item.what
            else {
                continue;
            };
            if plan.lane_gain(item.lane).is_none() {
                continue;
            }
            if *talk_percent != 100 && to + DUCK_RAMP > plan.first && from - DUCK_RAMP < plan.last {
                let curve = talk.get_or_insert_with(|| vec![1.0f32; length]);
                let factor = f32::from(*talk_percent) / 100.0;
                for n in (from - DUCK_RAMP).max(plan.first)..(to + DUCK_RAMP).min(plan.last) {
                    let inside = if n < from {
                        (n - (from - DUCK_RAMP)) as f32 / DUCK_RAMP as f32
                    } else if n >= to {
                        ((to + DUCK_RAMP) - n) as f32 / DUCK_RAMP as f32
                    } else {
                        1.0
                    };
                    let value = 1.0 + (factor - 1.0) * inside;
                    let slot = &mut curve[(n - plan.first) as usize];
                    // Two sounds at once: the one that asks for more wins, they do not add up.
                    if (value.ln()).abs() > (slot.ln()).abs() {
                        *slot = value;
                    }
                }
            }
            if *under_talk_percent != 100
                && to > plan.first
                && from < plan.last
                && talking.is_none()
            {
                talking = Some(talking_curve(plan, length));
            }
        }
        Ducking { talk, talking }
    }

    fn gain(&self, voice: &Voice, at: usize) -> f32 {
        match voice.kind {
            Kind::Speech => self.talk.as_ref().map_or(1.0, |c| c[at]),
            Kind::Extra { under_talk } => self
                .talking
                .as_ref()
                .map_or(1.0, |c| 1.0 + (under_talk - 1.0) * c[at]),
        }
    }
}

/// How much someone is talking at each sample of the window: 1 around words, falling to 0 over 0.1 s.
fn talking_curve(plan: &Plan, length: usize) -> Vec<f32> {
    let rate = plan.t.rate;
    let mut curve = vec![0.0f32; length];
    let reach = TALK_PAD + DUCK_RAMP;
    if plan.lane_gain(LaneKind::Main).is_none() {
        return curve;
    }
    for placed in &plan.layout.clips {
        let (from, to) = (sample_at(placed.from, rate), sample_at(placed.to, rate));
        if to + reach <= plan.first {
            continue;
        }
        if from - reach >= plan.last {
            break;
        }
        let clip = &plan.t.main[placed.index];
        let Source::Media(media) = clip.source else {
            continue;
        };
        if clip.muted {
            continue;
        }
        let Some(speech) = plan.library.speech.get(&media) else {
            continue;
        };
        let speed = i64::from(clip.speed_percent.max(1));
        let start = samples_of(clip.start);
        // The part of the footage whose words can reach the window.
        let (lo, hi) = (plan.first - reach, plan.last + reach);
        let footage =
            |n: i64| Ticks((start + ((n - from) * speed).div_euclid(100)) * TICKS_PER_SAMPLE);
        for (word_from, word_to) in words_between(speech, footage(lo), footage(hi)) {
            let on = |ticks: Ticks| from + ((samples_of(ticks) - start) * 100).div_euclid(speed);
            let (s, e) = (
                on(word_from).max(from) - TALK_PAD,
                on(word_to).min(to) + TALK_PAD,
            );
            for n in (s - DUCK_RAMP).max(plan.first)..(e + DUCK_RAMP).min(plan.last) {
                let v = if n < s {
                    (n - (s - DUCK_RAMP)) as f32 / DUCK_RAMP as f32
                } else if n >= e {
                    ((e + DUCK_RAMP) - n) as f32 / DUCK_RAMP as f32
                } else {
                    1.0
                };
                let slot = &mut curve[(n - plan.first) as usize];
                *slot = slot.max(v);
            }
        }
    }
    curve
}

/// The words that touch a stretch of a file. Words are in order of their start.
fn words_between(
    speech: &Speech,
    from: Ticks,
    to: Ticks,
) -> impl Iterator<Item = (Ticks, Ticks)> + '_ {
    // A word is never longer than 10 s, so nothing before this can reach `from`.
    let early = Ticks(from.0 - 10 * editor_core::time::TICKS_PER_SECOND);
    let begin = speech.words.partition_point(|w| w.start < early);
    speech.words[begin..]
        .iter()
        .take_while(move |w| w.start < to)
        .filter(move |w| w.end > from)
        .map(|w| (w.start, w.end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::*;

    /// Sound that is a sine of its own pitch for every file, as long as the test wants.
    struct Tones {
        /// For each media: Hz, amplitude, length in seconds.
        files: HashMap<MediaId, (f32, f32, f64)>,
        missing: Vec<MediaId>,
    }

    impl SoundFiles for Tones {
        fn read(&self, media: MediaId, from: Ticks, samples: usize) -> Option<Vec<f32>> {
            if self.missing.contains(&media) {
                return None;
            }
            let (hz, amp, length) = *self.files.get(&media)?;
            let first = from.0 / TICKS_PER_SAMPLE;
            let mut out = Vec::with_capacity(samples * 2);
            for i in 0..samples as i64 {
                let n = first + i;
                let v = if hz == 0.0 {
                    amp
                } else if (n as f64) < length * 48000.0 {
                    amp * (2.0 * std::f32::consts::PI * hz * (n as f32 / 48000.0)).sin()
                } else {
                    0.0
                };
                out.push(v);
                out.push(v);
            }
            Some(out)
        }
    }

    fn media(id: u32, kind: MediaKind) -> std::sync::Arc<Media> {
        std::sync::Arc::new(Media {
            id: MediaId(id),
            name: format!("m{id}"),
            path: String::new(),
            fingerprint: format!("test-fingerprint-{id}-{kind:?}"),
            kind,
            word_fixes: Vec::new(),
        })
    }

    fn video(id: u32) -> std::sync::Arc<Media> {
        media(
            id,
            MediaKind::Video {
                length: Ticks::from_seconds(100.0),
                rate: Rate::THIRTY,
                width: 640,
                height: 360,
                has_sound: true,
            },
        )
    }

    fn sound(id: u32) -> std::sync::Arc<Media> {
        media(
            id,
            MediaKind::Sound {
                length: Ticks::from_seconds(100.0),
            },
        )
    }

    fn tones(list: &[(u32, f32, f32)]) -> Tones {
        Tones {
            files: list
                .iter()
                .map(|(id, hz, amp)| (MediaId(*id), (*hz, *amp, 100.0)))
                .collect(),
            missing: Vec::new(),
        }
    }

    fn clip(id: u32, media: u32, start_s: f64, frames: i64) -> Clip {
        Clip::new(
            ClipId(id),
            Source::Media(MediaId(media)),
            Ticks::from_seconds(start_s),
            Frames(frames),
        )
    }

    struct Setup {
        project: Project,
        library: Library,
        timeline: Timeline,
    }

    fn setup(media: Vec<std::sync::Arc<Media>>, main: Vec<Clip>) -> Setup {
        let mut project = Project::new("t");
        project.media = media;
        let mut timeline = Timeline::new(TimelineId(1), "e");
        timeline.even_loudness = false;
        timeline.main = main;
        Setup {
            project,
            library: Library::default(),
            timeline,
        }
    }

    fn sound_item(id: u32, lane: LaneKind, media: u32, at: i64, frames: i64) -> Item {
        Item {
            id: ItemId(id),
            lane,
            row: 0,
            start: Anchor::Timeline(Frames(at)),
            end: End::After(Frames(frames)),
            what: What::Sound {
                media: MediaId(media),
                from: Ticks::ZERO,
                volume: 100,
                fade_in: Frames(0),
                fade_out: Frames(0),
                talk_percent: 100,
                under_talk_percent: 100,
            },
            by_hand: Vec::new(),
            inside: None,
        }
    }

    fn run(s: &Setup, files: &Tones, from: i64, frames: i64) -> Vec<f32> {
        let layout = lay_out(&s.timeline);
        mix(
            &s.project,
            &s.library,
            &s.timeline,
            &layout,
            files,
            Frames(from),
            samples_between(Frames(from), Frames(from + frames), s.timeline.rate),
        )
    }

    fn peak(v: &[f32]) -> f32 {
        v.iter().fold(0.0, |m, x| m.max(x.abs()))
    }

    fn rich() -> (Setup, Tones) {
        let mut main = vec![
            clip(1, 1, 10.0, 60),
            clip(2, 1, 40.0, 45),
            clip(3, 1, 20.0, 90),
            clip(4, 1, 20.0 + 3.0, 30),
        ];
        main[0].volume = 80;
        main[0].fade_in = Frames(6);
        main[1].speed_percent = 150;
        main[2].sound_early = Frames(5);
        main[2].fade_out = Frames(9);
        let mut s = setup(vec![video(1), sound(2), sound(3), video(4)], main);
        s.timeline.even_loudness = true;
        s.timeline.volume = 90;
        let mut effect = sound_item(1, LaneKind::SoundEffects, 3, 100, 40);
        if let What::Sound {
            talk_percent,
            fade_in,
            fade_out,
            ..
        } = &mut effect.what
        {
            *talk_percent = 40;
            *fade_in = Frames(3);
            *fade_out = Frames(6);
        }
        let mut music = sound_item(2, LaneKind::Music, 2, 0, 400);
        if let What::Sound {
            under_talk_percent,
            volume,
            ..
        } = &mut music.what
        {
            *under_talk_percent = 30;
            *volume = 60;
        }
        s.timeline.items = vec![effect, music];
        let mut words = Speech::default();
        for i in 0..40 {
            let at = Ticks::from_seconds(10.0 + f64::from(i) * 0.7);
            words.words.push(Word {
                start: at,
                end: at + Ticks::from_seconds(0.4),
                text: "w".into(),
                unsure: false,
            });
        }
        s.library
            .speech
            .insert(MediaId(1), std::sync::Arc::new(words));
        (
            s,
            tones(&[
                (1, 220.0, 0.3),
                (2, 330.0, 0.4),
                (3, 880.0, 0.5),
                (4, 440.0, 0.5),
            ]),
        )
    }

    #[test]
    fn one_call_gives_the_same_samples_as_ten() {
        let (s, files) = rich();
        let whole = run(&s, &files, 0, 240);
        assert!(peak(&whole) > 0.05, "the test needs something to hear");
        let mut parts = Vec::new();
        // Ten pieces of different, uneven lengths.
        let cuts = [0, 7, 31, 32, 80, 81, 133, 170, 199, 231, 240];
        for w in cuts.windows(2) {
            parts.extend(run(&s, &files, w[0], w[1] - w[0]));
        }
        assert_eq!(whole.len(), parts.len());
        assert!(
            whole == parts,
            "the pieces must be the same samples as the whole"
        );
    }

    #[test]
    fn it_is_the_same_at_29_97_frames() {
        let (mut s, files) = rich();
        s.timeline.rate = Rate {
            frames: 30000,
            seconds: 1001,
        };
        let whole = run(&s, &files, 0, 200);
        let mut parts = Vec::new();
        for w in [0, 3, 50, 51, 120, 200].windows(2) {
            parts.extend(run(&s, &files, w[0], w[1] - w[0]));
        }
        assert!(whole == parts);
    }

    #[test]
    fn volume_mute_and_lane_volume() {
        let mut main = vec![clip(1, 1, 0.0, 30)];
        main[0].volume = 50;
        let mut s = setup(vec![video(1)], main);
        let files = tones(&[(1, 440.0, 0.8)]);
        assert!((peak(&run(&s, &files, 0, 30)) - 0.4).abs() < 0.01);
        s.timeline.lanes.insert(
            LaneKind::Main,
            LaneSettings {
                volume: 50,
                ..LaneSettings::default()
            },
        );
        assert!((peak(&run(&s, &files, 0, 30)) - 0.2).abs() < 0.01);
        s.timeline.lanes.insert(
            LaneKind::Main,
            LaneSettings {
                muted: true,
                ..LaneSettings::default()
            },
        );
        assert_eq!(peak(&run(&s, &files, 0, 30)), 0.0);
        s.timeline.lanes.clear();
        s.timeline.main[0].muted = true;
        assert_eq!(peak(&run(&s, &files, 0, 30)), 0.0);
    }

    #[test]
    fn a_file_that_is_not_ready_is_silent_and_the_rest_plays() {
        let mut s = setup(vec![video(1), sound(2)], vec![clip(1, 1, 0.0, 30)]);
        s.timeline.items = vec![sound_item(1, LaneKind::Music, 2, 0, 30)];
        let mut files = tones(&[(1, 440.0, 0.5), (2, 100.0, 0.25)]);
        files.missing.push(MediaId(1));
        let heard = run(&s, &files, 0, 30);
        assert!((peak(&heard) - 0.25).abs() < 0.01);
    }

    #[test]
    fn a_cut_between_different_footage_dips_for_30_ms_and_a_seamless_one_does_not() {
        // Clip 2 continues clip 1 in the file; clip 3 does not continue clip 2.
        let main = vec![
            clip(1, 1, 0.0, 30),
            clip(2, 1, 1.0, 30),
            clip(3, 1, 50.0, 30),
        ];
        let s = setup(vec![video(1)], main);
        let files = tones(&[(1, 0.0, 0.5)]);
        let heard = run(&s, &files, 0, 90);
        let around =
            |frame: i64| &heard[(frame * 1600 * 2 - 96) as usize..(frame * 1600 * 2 + 96) as usize];
        assert!(peak(around(30)) > 0.45, "no dip where the footage goes on");
        let near = &heard[(60 * 1600 * 2 - 4) as usize..(60 * 1600 * 2 + 4) as usize];
        assert!(peak(near) < 0.02, "a join must be faded to nothing");
        assert!(
            peak(&heard[(60 * 1600 * 2 + 1500 * 2) as usize..(60 * 1600 * 2 + 1600 * 2) as usize])
                > 0.2,
            "and be back after 30 ms"
        );
    }

    #[test]
    fn a_sound_effect_turns_the_talking_down_and_music_gives_way_to_talking() {
        let mut s = setup(vec![video(1), sound(3)], vec![clip(1, 1, 0.0, 120)]);
        let mut effect = sound_item(1, LaneKind::SoundEffects, 3, 60, 30);
        if let What::Sound { talk_percent, .. } = &mut effect.what {
            *talk_percent = 25;
        }
        s.timeline.items = vec![effect];
        let files = tones(&[(1, 100.0, 0.8), (3, 1000.0, 0.0)]);
        let heard = run(&s, &files, 0, 120);
        let at = |frame: i64| peak(&heard[(frame * 3200) as usize..(frame * 3200 + 3200) as usize]);
        assert!((at(10) - 0.8).abs() < 0.01);
        assert!(
            (at(70) - 0.2).abs() < 0.01,
            "talking is at 25 % under the sound, was {}",
            at(70)
        );
        assert!((at(110) - 0.8).abs() < 0.01);

        // Music that gives way: words from 0 to 2 s only.
        let mut s = setup(vec![video(1), sound(2)], vec![clip(1, 1, 0.0, 120)]);
        s.timeline.main[0].muted = true;
        let mut music = sound_item(1, LaneKind::Music, 2, 0, 120);
        if let What::Sound {
            under_talk_percent, ..
        } = &mut music.what
        {
            *under_talk_percent = 20;
        }
        s.timeline.items = vec![music];
        let mut speech = Speech::default();
        speech.words.push(Word {
            start: Ticks::ZERO,
            end: Ticks::from_seconds(2.0),
            text: "hi".into(),
            unsure: false,
        });
        // Muted clips are no talking, so unmute but give the clip a silent file.
        s.timeline.main[0].muted = false;
        s.library
            .speech
            .insert(MediaId(1), std::sync::Arc::new(speech));
        let files = tones(&[(1, 100.0, 0.0), (2, 300.0, 0.5)]);
        let heard = run(&s, &files, 0, 120);
        let at = |frame: i64| peak(&heard[(frame * 3200) as usize..(frame * 3200 + 3200) as usize]);
        assert!((at(30) - 0.1).abs() < 0.01, "under talking, was {}", at(30));
        assert!(
            (at(100) - 0.5).abs() < 0.01,
            "and back after, was {}",
            at(100)
        );
    }

    #[test]
    fn speed_changes_the_length_and_keeps_the_pitch() {
        let mut main = vec![clip(1, 1, 0.0, 60)];
        main[0].speed_percent = 200;
        let s = setup(vec![video(1)], main);
        let files = tones(&[(1, 440.0, 0.5)]);
        let heard = run(&s, &files, 0, 60);
        // Count rising zero crossings of the left channel in the middle second.
        let left: Vec<f32> = heard.iter().step_by(2).copied().collect();
        let middle = &left[24000..72000];
        let crossings = middle
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count();
        assert!(
            (crossings as i32 - 440).abs() <= 12,
            "pitch stayed near 440 Hz, counted {crossings}"
        );
        assert!(
            peak(middle) > 0.35 && peak(middle) < 0.65,
            "level stays about the same, was {}",
            peak(middle)
        );
    }

    #[test]
    fn even_loudness_brings_a_quiet_clip_up() {
        let mut s = setup(
            vec![video(1), video(4)],
            vec![clip(1, 1, 0.0, 60), clip(2, 4, 0.0, 60)],
        );
        s.timeline.even_loudness = true;
        let files = tones(&[(1, 300.0, 0.05), (4, 300.0, 0.4)]);
        let heard = run(&s, &files, 0, 120);
        let (quiet, loud) = (
            peak(&heard[3200..60000]),
            peak(&heard[96000 + 3200..96000 + 60000]),
        );
        assert!(loud / quiet < 3.0, "levels came closer: {quiet} and {loud}");
    }

    /// Run with `--release --ignored --nocapture`: how long one second of finished sound takes.
    #[test]
    #[ignore]
    fn how_long_a_second_takes() {
        let (s, files) = rich();
        let layout = lay_out(&s.timeline);
        let mut worst = std::time::Duration::ZERO;
        let start = std::time::Instant::now();
        for second in 0..8 {
            let at = std::time::Instant::now();
            let _ = mix(
                &s.project,
                &s.library,
                &s.timeline,
                &layout,
                &files,
                Frames(second * 30),
                48000,
            );
            worst = worst.max(at.elapsed());
        }
        println!(
            "8 seconds mixed in {:?}, slowest second {:?}",
            start.elapsed(),
            worst
        );
    }
}
