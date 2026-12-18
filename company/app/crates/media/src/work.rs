//! The shared state of the media room, and the background work of the three ffmpeg threads.
//!
//! One queue: the next job is chosen when a thread is free, from what the person looks at, so a click
//! or a scroll changes the order at once. Jobs that are running finish, since they are short.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use editor_core::{
    Media, MediaId, MediaKind, Project, Refused, Span, Ticks, TimelineId, lay_out, refused,
};
use editor_desk::{Desk, Now};
use editor_messages::{
    Event, ExportOrder, Job, JobId, JobKind, JobState, LookingAt, MediaStatus, PIECE_SECONDS,
    PlayFrom, Plays, WordsStatus,
};

use crate::cache::{Cache, SOUND_KEPT, SOUND_SECONDS, sound_parts, temp_name, touch, write_whole};
use crate::ears::{self, Ears};
use crate::procs::{Procs, last_lines};
use crate::tools::Tools;

/// What one stretch of the sound pass gives back: the wave and the loudness.
/// Pictures: one sheet of small pictures covers this many seconds of video.
pub const SHEET_SECONDS: u32 = editor_messages::address::THUMB_SECONDS * editor_messages::address::SHEET;

/// One of the things that make a file ready, and how far it is.
pub struct ReadyPart {
    pub work: Work,
    pub what: &'static str,
    pub unit: &'static str,
    /// 0 to 1, below 1 until it is whole.
    pub fraction: f32,
    /// Made so far, and in all, in `unit`s. None once whole.
    pub counts: Option<(u32, u32)>,
}

type PassPart = Result<(Vec<u8>, Vec<u8>), Refused>;

/// One piece of background work for ffmpeg.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Work {
    /// One pass over the sound: wave, loudness, and a 16 kHz copy for Whisper.
    Audio(MediaId),
    /// Small pictures of the whole video.
    Thumbs(MediaId),
    /// 60 seconds of finished sound.
    Sound(MediaId, u32),
    /// 10 seconds of the preview copy.
    Piece(MediaId, u32),
    /// Does the picture already have captions on it.
    Facts(MediaId),
}

impl Work {
    pub fn media(self) -> MediaId {
        match self {
            Work::Audio(m)
            | Work::Thumbs(m)
            | Work::Sound(m, _)
            | Work::Piece(m, _)
            | Work::Facts(m) => m,
        }
    }
}

/// Someone asked for the words of `from..to` (seconds) of a file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WordsAsk {
    pub id: u32,
    pub media: MediaId,
    pub from: f64,
    pub to: f64,
}

pub struct ExportJob {
    pub id: JobId,
    pub timeline: TimelineId,
    pub order: ExportOrder,
    /// How many timelines this order made, to decide the name.
    pub several: bool,
    /// Set for a preview of a slice: its fingerprint, which names the file.
    pub preview: Option<String>,
    /// The project as it was when the person asked.
    pub then: Now,
}

#[derive(Default)]
pub struct State {
    pub looking_at: Option<LookingAt>,
    pub original_plays: Vec<(MediaId, Plays)>,
    pub running: HashSet<Work>,
    pub failed: HashMap<Work, String>,
    /// Asked for by someone, newest last. Done before everything else.
    pub wanted: Vec<Work>,
    /// Stretches of files whose words someone asked for, newest last. Nothing is listened to without one.
    pub words_asks: Vec<WordsAsk>,
    pub next_ask: u32,
    /// How many 10 ms frames of the sound each stretch of the sound pass has made so far, in all.
    pub audio_frames: HashMap<MediaId, usize>,
    /// When the work that is running began, to say how long is left.
    pub began: HashMap<Work, Instant>,
    pub waves: HashMap<MediaId, Arc<Vec<u8>>>,
    pub ears: HashMap<MediaId, Arc<Ears>>,
    pub dirs: HashMap<MediaId, (String, PathBuf)>,
    pub delays: HashMap<MediaId, f64>,
    pub words_running: Option<MediaId>,
    /// Seconds of speech Whisper wrote down for each second it worked, in the last part.
    pub words_speed: Option<f64>,
    pub words_failed: HashMap<MediaId, String>,
    pub exports: VecDeque<ExportJob>,
    pub export_jobs: Vec<Job>,
    /// Previews of slices, by fingerprint, and the ones that wait to be made. See `previews.rs`.
    pub previews: HashMap<String, editor_messages::Preview>,
    pub preview_queue: VecDeque<ExportJob>,
    /// The preview being made now, with its job, so that `progress` can tell where it is.
    pub preview_running: Option<(JobId, String)>,
    pub cancelled: HashSet<JobId>,
    pub next_job: u32,
    pub dirty_media: HashSet<MediaId>,
    pub dirty_jobs: bool,
    pub encoder: Option<&'static str>,
    pub facts_known: HashSet<MediaId>,
    pub last_trim: Option<Instant>,
}

pub struct Shared {
    pub desk: Arc<Desk>,
    pub tools: Tools,
    pub procs: Procs,
    pub cache: Cache,
    pub state: Mutex<State>,
    /// Woken when there may be new work, or when we are stopping.
    pub wake: Condvar,
    /// Woken when a job or some words changed.
    pub changed: Condvar,
    pub paused: AtomicBool,
}

/// What the person is looking at, worked out from the timeline.
#[derive(Default)]
pub struct Focus {
    pub playhead: Option<(MediaId, Ticks)>,
    pub playing: bool,
    pub visible: HashSet<MediaId>,
    pub used: HashSet<MediaId>,
}

impl Focus {
    /// 0 is first.
    pub fn rank(&self, media: MediaId) -> u32 {
        match self.playhead {
            Some((m, _)) if m == media => 0,
            _ if self.visible.contains(&media) => 1,
            _ if self.used.contains(&media) => 2,
            _ => 3,
        }
    }
}

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn stopping(&self) -> bool {
        self.procs.is_stopping()
    }

    pub fn mark_jobs(&self) {
        self.lock().dirty_jobs = true;
    }

    /// The cache folder of one file, remembered so that reading sound stays cheap.
    pub fn dir_of(&self, media: &Media) -> PathBuf {
        self.dir(media)
    }

    pub fn dir(&self, media: &Media) -> PathBuf {
        if let Some((fingerprint, dir)) = self.lock().dirs.get(&media.id)
            && *fingerprint == media.fingerprint
        {
            return dir.clone();
        }
        let dir = self.cache.folder(media);
        self.lock()
            .dirs
            .insert(media.id, (media.fingerprint.clone(), dir.clone()));
        dir
    }

    pub fn media_of(&self, id: MediaId) -> Option<Media> {
        self.desk.now().project.media(id).cloned()
    }

    pub fn focus(&self, project: &Project) -> Focus {
        let mut focus = Focus::default();
        for t in &project.timelines {
            focus.used.extend(
                t.main
                    .iter()
                    .filter(|c| c.is_live())
                    .filter_map(|c| c.media()),
            );
            focus
                .used
                .extend(t.items.iter().filter_map(|i| i.what.media()));
        }
        let Some(looking) = self.lock().looking_at else {
            return focus;
        };
        focus.playing = looking.playing;
        let Some(t) = project.timeline(looking.timeline) else {
            return focus;
        };
        let layout = lay_out(t);
        for placed in layout
            .clips
            .iter()
            .filter(|p| p.to > looking.from && p.from < looking.to)
        {
            if let Some(media) = t.main[placed.index].media() {
                focus.visible.insert(media);
            }
        }
        if let Some((clip, at)) = layout.footage_at(t, looking.playhead)
            && let Some(media) = t.clip(clip).and_then(|c| c.media())
        {
            focus.playhead = Some((media, at));
        }
        focus
    }

    // ---- What is ready ----

    fn audio_done(&self, media: &Media) -> bool {
        let dir = self.dir(media);
        dir.join("wave.bin").exists() && dir.join("loud.bin").exists()
    }

    pub(crate) fn thumbs_done(&self, media: &Media) -> bool {
        self.dir(media).join("thumbs").join("done").exists()
    }

    fn plays_how(&self, media: MediaId) -> Option<Plays> {
        self.lock()
            .original_plays
            .iter()
            .find(|(id, _)| *id == media)
            .map(|(_, how)| *how)
    }

    pub fn needs_pieces(&self, media: &Media) -> bool {
        matches!(media.kind, MediaKind::Video { .. })
            && matches!(self.plays_how(media.id), Some(Plays::Slowly | Plays::Not))
    }

    pub fn pieces_total(media: &Media) -> u32 {
        media
            .kind
            .length()
            .map_or(0, |l| (l.seconds() / PIECE_SECONDS as f64).ceil() as u32)
    }

    pub fn pieces_ready(&self, media: &Media) -> Vec<u32> {
        let mut ready: Vec<u32> = std::fs::read_dir(self.dir(media).join("pieces"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                e.file_name()
                    .to_string_lossy()
                    .strip_suffix(".mp4")
                    .and_then(|n| n.parse().ok())
            })
            .collect();
        ready.sort_unstable();
        ready
    }

    pub fn status(&self, media: &Media, now: &Now) -> MediaStatus {
        let missing = !Path::new(&media.path).exists() || crate::probe::size_changed(media);
        let how = self.plays_how(media.id);
        let plays = match how {
            None => PlayFrom::Unknown,
            Some(Plays::Well) => PlayFrom::Original,
            Some(Plays::Slowly) => PlayFrom::Pieces {
                ready: self.pieces_ready(media),
                original_plays: true,
            },
            Some(Plays::Not) => PlayFrom::Pieces {
                ready: self.pieces_ready(media),
                original_plays: false,
            },
        };
        let parts: Vec<f32> = self.parts(media).into_iter().map(|p| p.fraction).collect();
        let ready = if parts.is_empty() {
            100
        } else {
            // 100 only when every part is whole: a part that is nearly there shows 99.
            let whole = parts.iter().all(|f| *f >= 1.0);
            if whole {
                100
            } else {
                ((parts.iter().sum::<f32>() / parts.len() as f32 * 100.0) as u8).min(99)
            }
        };
        let words_heard = now
            .library
            .speech
            .get(&media.id)
            .map(|s| {
                if s.finished {
                    vec![Span {
                        from: Ticks::ZERO,
                        to: media.kind.length().unwrap_or_default(),
                    }]
                } else {
                    s.heard_stretches()
                }
            })
            .unwrap_or_default();
        MediaStatus {
            id: media.id,
            missing,
            plays,
            ready,
            words: self.words_status(media, now),
            app_sound: is_library_sound(media, now),
            words_heard,
        }
    }

    /// The things that make a file ready, each with how far it is: `what` for the job line, how many of how
    /// many, and about how long is left.
    pub fn parts(&self, media: &Media) -> Vec<ReadyPart> {
        let mut out = Vec::new();
        let length = media.kind.length().map_or(0.0, |l| l.seconds());
        if media.kind.has_sound() {
            let (fraction, counts) = if self.audio_done(media) {
                (1.0, None)
            } else {
                let total = (length * 100.0).max(1.0);
                let made = self
                    .lock()
                    .audio_frames
                    .get(&media.id)
                    .copied()
                    .unwrap_or(0) as f64;
                (
                    (made / total).clamp(0.0, 0.99) as f32,
                    Some((
                        (made / 100.0 / 60.0).floor() as u32,
                        (length / 60.0).ceil() as u32,
                    )),
                )
            };
            out.push(ReadyPart {
                work: Work::Audio(media.id),
                what: "Sound",
                unit: "min",
                fraction,
                counts,
            });
        }
        if matches!(
            media.kind,
            MediaKind::Video { .. } | MediaKind::Image { .. } | MediaKind::Loop { .. }
        ) {
            let (fraction, counts) = if self.thumbs_done(media) {
                (1.0, None)
            } else {
                let total = Self::sheets_total(media).max(1);
                let made = self.sheets_made(media).min(total);
                (
                    (made as f32 / total as f32).min(0.99),
                    Some((made, total)),
                )
            };
            out.push(ReadyPart {
                work: Work::Thumbs(media.id),
                what: "Pictures",
                unit: "sheets",
                fraction,
                counts,
            });
        }
        if self.needs_pieces(media) {
            let (made, total) = (
                self.pieces_ready(media).len() as u32,
                Self::pieces_total(media).max(1),
            );
            out.push(ReadyPart {
                work: Work::Piece(media.id, 0),
                what: "Preview copy",
                unit: "pieces",
                fraction: made as f32 / total as f32,
                counts: (made < total).then_some((made, total)),
            });
        }
        out
    }

    /// How many sheets of small pictures a file has when all are made.
    pub fn sheets_total(media: &Media) -> u32 {
        match media.kind {
            MediaKind::Video { length, .. } | MediaKind::Loop { length, .. } => {
                (length.seconds() / f64::from(SHEET_SECONDS)).ceil().max(1.0) as u32
            }
            _ => 1,
        }
    }

    /// How many sheets are on disk now.
    pub fn sheets_made(&self, media: &Media) -> u32 {
        std::fs::read_dir(self.dir(media).join("thumbs"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".jpg"))
            .count() as u32
    }

    /// About how many seconds are left of work that began `began` ago and is `fraction` done.
    pub fn seconds_left(&self, work: Work, fraction: f32) -> Option<u32> {
        let began = self.lock().began.get(&work).copied()?;
        if fraction < 0.03 || fraction >= 1.0 {
            return None;
        }
        let spent = began.elapsed().as_secs_f64();
        Some((spent * f64::from(1.0 - fraction) / f64::from(fraction)).ceil() as u32)
    }

    pub fn words_status(&self, media: &Media, now: &Now) -> WordsStatus {
        if !media.kind.has_sound() || is_library_sound(media, now) || is_short_sound(media) {
            return WordsStatus::NoSpeech;
        }
        if let Some(message) = self.lock().words_failed.get(&media.id) {
            return WordsStatus::Failed {
                message: message.clone(),
            };
        }
        let speech = now.library.speech.get(&media.id);
        if speech.is_none_or(|s| !s.finished)
            && let Some(message) = self.tools.whisper_missing()
        {
            // Not kept as a failure of this file: once the model is put in place, the words start by themselves.
            return WordsStatus::Failed { message };
        }
        if let Some(speech) = speech
            && speech.finished
        {
            return if speech.words.is_empty() {
                WordsStatus::NoSpeech
            } else {
                WordsStatus::Done
            };
        }
        // What was asked for and is not there yet: the newest ask first, as it is made first.
        let asked = self
            .lock()
            .words_asks
            .iter()
            .rev()
            .find(|a| a.media == media.id)
            .copied();
        if let Some(ask) = asked {
            return WordsStatus::Working {
                percent: ask_percent(speech, &ask),
            };
        }
        match speech {
            Some(speech) if !speech.heard.is_empty() => WordsStatus::Partial {
                percent: heard_percent(speech, media),
            },
            _ => WordsStatus::NotStarted,
        }
    }

    // ---- Choosing work ----

    /// Everything that could be done, with a score: lower goes first.
    fn candidates(&self, now: &Now) -> Vec<(u32, Work)> {
        let focus = self.focus(&now.project);
        let (wanted, running, failed) = {
            let s = self.lock();
            (s.wanted.clone(), s.running.clone(), s.failed.clone())
        };
        let mut out: Vec<(u32, Work)> = Vec::new();
        for (i, work) in wanted.iter().rev().enumerate() {
            out.push((i as u32, *work));
        }
        for media in now
            .project
            .media
            .iter()
            .filter(|m| Path::new(&m.path).exists())
        {
            let rank = focus.rank(media.id) * 1000;
            let id = media.id;
            if media.kind.has_sound() && !self.audio_done(media) {
                out.push((rank + 10, Work::Audio(id)));
            }
            let pictures = matches!(
                media.kind,
                MediaKind::Video { .. } | MediaKind::Image { .. } | MediaKind::Loop { .. }
            );
            if pictures && !self.thumbs_done(media) {
                out.push((rank + 20, Work::Thumbs(id)));
            }
            if matches!(media.kind, MediaKind::Video { .. })
                && !self.lock().facts_known.contains(&id)
                && !now.library.facts.contains_key(&id)
            {
                out.push((rank + 30, Work::Facts(id)));
            }
            if self.needs_pieces(media) {
                let ready = self.pieces_ready(media);
                let total = Self::pieces_total(media);
                let near = match focus.playhead {
                    Some((m, at)) if m == id => (at.seconds() / PIECE_SECONDS as f64) as u32,
                    _ => 0,
                };
                // The first piece not made, from the playhead on, then from the start.
                let next = (near..total)
                    .chain(0..near)
                    .find(|n| ready.binary_search(n).is_err());
                if let Some(n) = next {
                    let close =
                        n >= near && n - near < 3 && focus.playhead.is_some_and(|(m, _)| m == id);
                    out.push((if close { 2 } else { rank + 40 }, Work::Piece(id, n)));
                }
            }
            // While playing, the sound a minute ahead is made before it is needed.
            if let Some((m, at)) = focus.playhead
                && m == id
                && media.kind.has_sound()
            {
                let part = (at.seconds() / SOUND_SECONDS as f64) as u32;
                let last = sound_parts(media.kind.length().unwrap_or_default());
                for n in part..(part + 2).min(last) {
                    if !self.sound_path(media, n).exists() {
                        out.push((
                            3 + n - part + if focus.playing { 0 } else { 50 },
                            Work::Sound(id, n),
                        ));
                    }
                }
            }
        }
        out.retain(|(_, w)| !running.contains(w) && !failed.contains_key(w));
        out
    }

    fn pick(&self) -> Option<Work> {
        let now = self.desk.now();
        let mut candidates = self.candidates(&now);
        candidates.sort_by_key(|c| c.0);
        let mut state = self.lock();
        let (_, work) = candidates
            .into_iter()
            .find(|(_, w)| !state.running.contains(w))?;
        state.running.insert(work);
        state.began.insert(work, Instant::now());
        state.wanted.retain(|w| *w != work);
        state.dirty_jobs = true;
        Some(work)
    }

    /// Ask for something to be made first. Used when the page or Claude asks for what is not there yet.
    pub fn want(&self, work: Work) {
        let mut state = self.lock();
        if !state.wanted.contains(&work) && !state.running.contains(&work) {
            state.wanted.push(work);
            state.wanted.truncate(50);
            drop(state);
            self.wake.notify_all();
        }
    }

    // ---- The three ffmpeg threads ----

    pub fn ffmpeg_thread(self: &Arc<Self>) {
        while !self.stopping() {
            let work = if self.paused.load(Ordering::SeqCst) {
                None
            } else {
                self.pick()
            };
            let Some(work) = work else {
                let state = self.lock();
                // A short sleep, because looking somewhere else changes what is first without a call to us.
                let _ = self.wake.wait_timeout(state, Duration::from_millis(1000));
                continue;
            };
            let result = self.do_work(work);
            let mut state = self.lock();
            state.running.remove(&work);
            state.began.remove(&work);
            if let Err(problem) = result
                && !self.stopping()
            {
                state.failed.insert(work, problem.message);
            }
            state.dirty_media.insert(work.media());
            state.dirty_jobs = true;
            drop(state);
            self.changed.notify_all();
            self.trim_sometimes();
        }
    }

    /// Keeps the cache under its limit. Looking at all files takes a moment, so not after every job.
    fn trim_sometimes(&self) {
        let mut state = self.lock();
        if state
            .last_trim
            .is_some_and(|t| t.elapsed() < Duration::from_secs(20))
        {
            return;
        }
        state.last_trim = Some(Instant::now());
        drop(state);
        let now = self.desk.now();
        let keep: Vec<PathBuf> = self
            .focus(&now.project)
            .playhead
            .and_then(|(m, _)| now.project.media(m))
            .map(|m| self.dir(m))
            .into_iter()
            .collect();
        self.cache.trim(&keep);
    }

    fn do_work(&self, work: Work) -> Result<(), Refused> {
        let media = self
            .media_of(work.media())
            .ok_or_else(|| refused("no_such_media", "That file is not in the project."))?;
        if !Path::new(&media.path).exists() {
            return Err(refused(
                "missing",
                format!("{} is not where it was.", media.name),
            ));
        }
        match work {
            Work::Audio(_) => self.audio_pass(&media),
            Work::Thumbs(_) => self.thumbs_pass(&media),
            Work::Sound(_, n) => self.sound_piece(&media, n).map(|_| ()),
            Work::Piece(_, n) => self.preview_piece(&media, n),
            Work::Facts(_) => crate::facts::look(self, &media),
        }
    }

    // ---- Sound for playing ----

    pub fn sound_path(&self, media: &Media, n: u32) -> PathBuf {
        self.dir(media).join("sound").join(format!("{n}.s16"))
    }

    /// Make one 60 second part of the sound, 48 kHz stereo, 16 bit. Gives the file.
    pub fn sound_piece(&self, media: &Media, n: u32) -> Result<PathBuf, Refused> {
        let path = self.sound_path(media, n);
        if path.exists() {
            return Ok(path);
        }
        make_dir(path.parent())?;
        let part = temp_name(&path);
        let mut command = self.tools.ffmpeg();
        command
            .args([
                "-ss",
                &(i64::from(n) * SOUND_SECONDS).to_string(),
                "-t",
                &SOUND_SECONDS.to_string(),
                "-i",
            ])
            .arg(&media.path);
        command
            .args([
                "-vn", "-map", "0:a:0", "-ac", "2", "-ar", "48000", "-f", "s16le",
            ])
            .arg(&part);
        self.procs.run_ok(command).inspect_err(|_| {
            // A file with no sound: leave nothing half made.
            let _ = std::fs::remove_file(&part);
        })?;
        std::fs::rename(&part, &path)
            .map_err(|e| refused("cannot_write", format!("Can't save sound: {e}")))?;
        self.keep_latest_sound(media);
        Ok(path)
    }

    /// Keep the latest 60 minutes of one file's sound, and forget the parts used longest ago.
    fn keep_latest_sound(&self, media: &Media) {
        let folder = self.dir(media).join("sound");
        let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(&folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .filter(|(_, p)| p.extension().is_some_and(|x| x == "s16"))
            .collect();
        if files.len() > SOUND_KEPT {
            files.sort();
            for (_, path) in &files[..files.len() - SOUND_KEPT] {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    /// Read finished sound as floats: `samples` stereo pairs from `from`. None if a part is not made.
    pub fn read_sound(
        &self,
        media: MediaId,
        from: Ticks,
        samples: usize,
        make_now: bool,
    ) -> Option<Vec<f32>> {
        let file = self.media_of(media)?;
        if !file.kind.has_sound() {
            return Some(vec![0.0; samples * 2]);
        }
        let length = file.kind.length().unwrap_or_default();
        let first = from.0.div_euclid(14_700);
        // The whole sound of a long file, made once in the background: any place is a read, no waiting.
        let whole = self.dir(&file).join(crate::flat::FULL_SOUND);
        if first >= 0 && whole.exists() {
            return read_samples(&whole, first as u64, samples);
        }
        let per_part = SOUND_SECONDS * 48_000;
        let parts = i64::from(sound_parts(length));
        let mut out = vec![0.0f32; samples * 2];
        let mut at = first;
        let end = first + samples as i64;
        while at < end {
            let n = at.div_euclid(per_part);
            let part_end = (n + 1) * per_part;
            let upto = end.min(part_end);
            if n >= 0 && n < parts {
                let path = if make_now {
                    self.sound_piece(&file, n as u32).ok()?
                } else {
                    self.sound_path(&file, n as u32)
                };
                match read_samples(&path, (at - n * per_part) as u64, (upto - at) as usize) {
                    Some(values) => out[((at - first) * 2) as usize..((upto - first) * 2) as usize]
                        .copy_from_slice(&values),
                    None => {
                        self.want(Work::Sound(media, n as u32));
                        return None;
                    }
                }
            }
            at = upto;
        }
        Some(out)
    }

    // ---- The three kinds of picture work ----

    fn thumbs_pass(&self, media: &Media) -> Result<(), Refused> {
        let folder = self.dir(media).join("thumbs");
        let _ = std::fs::remove_dir_all(&folder);
        make_dir(Some(&folder))?;
        let ranges = thumb_ranges(media);
        let results: Vec<Result<(), Refused>> = std::thread::scope(|scope| {
            let started: Vec<_> = ranges
                .iter()
                .map(|range| {
                    let folder = &folder;
                    scope.spawn(move || self.thumbs_range(media, folder, *range))
                })
                .collect();
            started
                .into_iter()
                .map(|t| {
                    t.join()
                        .unwrap_or_else(|_| Err(refused("internal", "The picture pass stopped.")))
                })
                .collect()
        });
        for result in results {
            result?;
        }
        write_whole(&folder.join("done"), b"1").map_err(|e| refused("cannot_write", e.to_string()))
    }

    /// Make the sheets `first..first + count` (the last range goes to the end): one ffmpeg that looks at
    /// its own part of the file. Sheets are numbered over the whole file, so the ranges do not meet.
    fn thumbs_range(
        &self,
        media: &Media,
        folder: &Path,
        range: ThumbRange,
    ) -> Result<(), Refused> {
        let tile = format!(
            "scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,tile={n}x1",
            w = editor_messages::address::THUMB_WIDTH,
            h = editor_messages::address::THUMB_HEIGHT,
            n = editor_messages::address::SHEET
        );
        let mut command = self.tools.ffmpeg();
        let filter = if matches!(media.kind, MediaKind::Video { .. }) {
            // Only key frames are decoded. `fps` then makes exactly one picture every few seconds
            // out of them. One thread each: the ranges run side by side.
            command.args(["-threads", "1", "-skip_frame", "nokey"]);
            if range.from_seconds > 0 {
                command.args(["-ss", &range.from_seconds.to_string()]);
            }
            if let Some(count) = range.seconds {
                command.args(["-t", &count.to_string()]);
            }
            format!("fps=1/{},{tile}", editor_messages::address::THUMB_SECONDS)
        } else {
            tile
        };
        command.arg("-i").arg(&media.path);
        command.args([
            "-an",
            "-vf",
            &filter,
            "-q:v",
            "6",
            "-fps_mode",
            "passthrough",
            "-f",
            "image2",
            "-atomic_writing",
            "1",
            "-start_number",
            &range.first_sheet.to_string(),
        ]);
        // Exactly its own sheets: the picture filter may find one more frame at the very end of its part, and
        // that would be a sheet that belongs to the next range.
        if let Some(seconds) = range.seconds.filter(|_| matches!(media.kind, MediaKind::Video { .. })) {
            command.args(["-frames:v", &(seconds / SHEET_SECONDS).to_string()]);
        }
        command.arg(folder.join("%d.jpg"));
        self.procs.run_ok(command)?;
        Ok(())
    }

    fn preview_piece(&self, media: &Media, n: u32) -> Result<(), Refused> {
        let folder = self.dir(media).join("pieces");
        make_dir(Some(&folder))?;
        let path = folder.join(format!("{n}.mp4"));
        let part = temp_name(&path);
        let encoder = self.encoder()?;
        let mut command = self.tools.ffmpeg();
        command
            .args([
                "-ss",
                &(i64::from(n) * PIECE_SECONDS).to_string(),
                "-t",
                &PIECE_SECONDS.to_string(),
                "-i",
            ])
            .arg(&media.path);
        // 540p at 30 frames, a full frame every half second: any piece can be played from its start,
        // and a jump inside it is short.
        command.args([
            "-an",
            "-vf",
            "scale=-2:'min(540,ih)',fps=30",
            "-c:v",
            encoder,
            "-g",
            "15",
            "-bf",
            "0",
        ]);
        if encoder == "h264_nvenc" {
            command.args(["-preset", "p1", "-rc", "vbr", "-cq", "28", "-b:v", "0"]);
        } else {
            command.args(["-b:v", "4M"]);
        }
        command.args(["-f", "mp4"]).arg(&part);
        self.procs.run_ok(command)?;
        std::fs::rename(&part, &path)
            .map_err(|e| refused("cannot_write", format!("Can't save a preview piece: {e}")))
    }

    /// The video encoder that works here: the graphics card's, else Windows'. Tried once with one frame.
    pub fn encoder(&self) -> Result<&'static str, Refused> {
        if let Some(found) = self.lock().encoder {
            return Ok(found);
        }
        for name in ["h264_nvenc", "h264_mf"] {
            let mut command = self.tools.ffmpeg();
            command.args([
                "-f",
                "lavfi",
                "-i",
                "color=c=black:s=256x144:r=30:d=0.2",
                "-frames:v",
                "1",
                "-c:v",
                name,
                "-f",
                "null",
                "-",
            ]);
            if self.procs.run_ok(command).is_ok() {
                self.lock().encoder = Some(name);
                return Ok(name);
            }
        }
        Err(refused(
            "no_encoder",
            "This computer has no video encoder we can use (h264_nvenc and h264_mf both failed).",
        ))
    }

    // ---- The one pass over the sound ----

    /// One pass over the sound makes the wave, the loudness, and a 16 kHz copy for Whisper. A long file
    /// is cut into three stretches that three ffmpeg programs decode at the same time.
    fn audio_pass(&self, media: &Media) -> Result<(), Refused> {
        let dir = self.dir(media);
        let length = media.kind.length().map_or(0.0, |l| l.seconds());
        let parts = if length > 900.0 { 3 } else { 1 };
        // Whole tenths of a second, so that every stretch starts on a frame of loudness.
        let each = ((length / parts as f64) / 0.01).ceil() * 0.01;
        let shown: Mutex<Vec<Vec<u8>>> = Mutex::new(vec![Vec::new(); parts]);
        let results: Vec<PassPart> = std::thread::scope(|scope| {
            let started: Vec<_> = (0..parts)
                .map(|n| {
                    let (from, count) = (
                        n as f64 * each,
                        if n + 1 < parts { Some(each) } else { None },
                    );
                    let (dir, shown) = (&dir, &shown);
                    scope.spawn(move || {
                        self.audio_stretch(
                            media,
                            dir,
                            (n, from, count),
                            shown,
                            (each * 100.0).round() as usize,
                        )
                    })
                })
                .collect();
            started
                .into_iter()
                .map(|t| {
                    t.join()
                        .unwrap_or_else(|_| Err(refused("internal", "The sound pass stopped.")))
                })
                .collect()
        });
        let (mut peaks, mut loud) = (Vec::new(), Vec::new());
        for result in results {
            let (p, l) = result?;
            peaks.extend(p);
            loud.extend(l);
        }
        let failed =
            |e: std::io::Error| refused("cannot_write", format!("Can't save the sound wave: {e}"));
        // Join the stretches into the one file Whisper reads.
        let raw = dir.join("audio16k.s16");
        let part = temp_name(&raw);
        {
            let mut out = std::io::BufWriter::new(std::fs::File::create(&part).map_err(failed)?);
            for n in 0..parts {
                let piece = dir.join(format!("audio16k.{n}.s16"));
                std::io::copy(&mut std::fs::File::open(&piece).map_err(failed)?, &mut out)
                    .map_err(failed)?;
                let _ = std::fs::remove_file(piece);
            }
            std::io::Write::flush(&mut out).map_err(failed)?;
        }
        std::fs::rename(&part, &raw).map_err(failed)?;
        write_whole(&dir.join("wave.bin"), &peaks).map_err(failed)?;
        write_whole(&dir.join("loud.bin"), &loud).map_err(failed)?;
        let mut state = self.lock();
        state.waves.insert(media.id, Arc::new(peaks));
        state.ears.remove(&media.id);
        drop(state);
        self.wake.notify_all();
        Ok(())
    }

    /// Decode one stretch of the sound (`count` seconds from `from`, or to the end) to 16 kHz mono.
    /// Writes it to its own file, and gives the peaks and loudness of every 10 ms.
    fn audio_stretch(
        &self,
        media: &Media,
        dir: &Path,
        which: (usize, f64, Option<f64>),
        shown: &Mutex<Vec<Vec<u8>>>,
        frames_each: usize,
    ) -> Result<(Vec<u8>, Vec<u8>), Refused> {
        let (n, from, count) = which;
        let failed =
            |e: std::io::Error| refused("cannot_write", format!("Can't save the sound: {e}"));
        let mut command = self.tools.ffmpeg();
        command.args(["-ss", &format!("{from:.2}")]);
        if let Some(count) = count {
            command.args(["-t", &format!("{count:.2}")]);
        }
        command.arg("-i").arg(&media.path);
        command.args([
            "-vn", "-map", "0:a:0", "-ac", "1", "-ar", "16000", "-f", "s16le", "pipe:1",
        ]);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = self.procs.spawn(&mut command)?;
        let id = child.id();
        let mut errors = child.stderr.take();
        let reader = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = errors.as_mut().map(|e| e.read_to_string(&mut text));
            text
        });
        let file_path = dir.join(format!("audio16k.{n}.s16"));
        let mut file = std::io::BufWriter::new(std::fs::File::create(&file_path).map_err(failed)?);
        // Every stretch but the last is cut to the exact number of samples, so nothing drifts.
        let wanted = count.map(|c| (c * 16_000.0).round() as usize * 2);
        let (mut peaks, mut loud): (Vec<u8>, Vec<u8>) = (Vec::new(), Vec::new());
        let (mut leftover, mut written) = (Vec::new(), 0usize);
        let mut shown_at = Instant::now();
        let mut buffer = vec![0u8; 1 << 16];
        if let Some(mut out) = child.stdout.take() {
            loop {
                let got = out.read(&mut buffer).unwrap_or(0);
                if got == 0 {
                    break;
                }
                let mut chunk = &buffer[..got];
                if let Some(wanted) = wanted {
                    chunk = &chunk[..chunk.len().min(wanted.saturating_sub(written))];
                }
                std::io::Write::write_all(&mut file, chunk).map_err(failed)?;
                written += chunk.len();
                leftover.extend_from_slice(chunk);
                let whole = leftover.len() / 320 * 320;
                for tenth in leftover[..whole].as_chunks::<320>().0.iter() {
                    let samples: Vec<i16> = tenth
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|b| i16::from_le_bytes([b[0], b[1]]))
                        .collect();
                    peaks.push(ears::peak_of(&samples));
                    loud.push(ears::loudness_of(&samples));
                }
                leftover.drain(..whole);
                if shown_at.elapsed() > Duration::from_secs(1) {
                    shown_at = Instant::now();
                    self.show_wave(media.id, n, &peaks, shown, frames_each);
                }
            }
        }
        let status = child.wait();
        self.procs.finished(id);
        let errors = reader.join().unwrap_or_default();
        if !status.map(|s| s.success()).unwrap_or(false) {
            return Err(refused("tool_failed", last_lines(&errors)));
        }
        // A stretch that came out short is filled with silence.
        if let Some(wanted) = wanted {
            let missing = wanted.saturating_sub(written);
            std::io::Write::write_all(&mut file, &vec![0u8; missing]).map_err(failed)?;
            peaks.resize(wanted / 320, 0);
            loud.resize(wanted / 320, 0);
        }
        std::io::Write::flush(&mut file).map_err(failed)?;
        Ok((peaks, loud))
    }

    /// The wave grows on screen while it is made: the stretches so far, side by side.
    fn show_wave(
        &self,
        media: MediaId,
        n: usize,
        peaks: &[u8],
        shown: &Mutex<Vec<Vec<u8>>>,
        frames_each: usize,
    ) {
        let mut all = shown.lock().unwrap_or_else(PoisonError::into_inner);
        all[n] = peaks.to_vec();
        let mut joined = Vec::new();
        for (i, part) in all.iter().enumerate() {
            // Stretches that are not there yet are flat, so that the ones that are stay in place.
            joined.extend_from_slice(part);
            if i + 1 < all.len() {
                joined.resize(joined.len() + frames_each.saturating_sub(part.len()), 0);
            }
        }
        let made: usize = all.iter().map(Vec::len).sum();
        drop(all);
        let mut state = self.lock();
        state.audio_frames.insert(media, made);
        state.waves.insert(media, Arc::new(joined));
        state.dirty_media.insert(media);
    }

    /// The loudness of a file, once its sound has been looked at.
    pub fn ears(&self, media: &Media) -> Option<Arc<Ears>> {
        if let Some(found) = self.lock().ears.get(&media.id) {
            return Some(found.clone());
        }
        let loud = std::fs::read(self.dir(media).join("loud.bin")).ok()?;
        let ears = Arc::new(Ears::new(loud));
        self.lock().ears.insert(media.id, ears.clone());
        Some(ears)
    }

    /// The finest level of the sound wave, from memory or from the cache.
    pub fn wave_base(&self, media: &Media) -> Option<Arc<Vec<u8>>> {
        if let Some(found) = self.lock().waves.get(&media.id) {
            return Some(found.clone());
        }
        let bytes = Arc::new(std::fs::read(self.dir(media).join("wave.bin")).ok()?);
        self.lock().waves.insert(media.id, bytes.clone());
        Some(bytes)
    }

    // ---- Telling the page ----

    /// Sends what changed, at most four times a second.
    pub fn ticker_thread(self: &Arc<Self>) {
        let mut ticks = 0u32;
        while !self.stopping() {
            std::thread::sleep(Duration::from_millis(250));
            ticks = ticks.wrapping_add(1);
            let (media, jobs) = {
                let mut state = self.lock();
                // What is running moves on disk without anyone telling us: once a second, look again, so the
                // counts and the time left never stand still while work goes on.
                if ticks.is_multiple_of(4) {
                    let busy: Vec<MediaId> = state.running.iter().map(|w| w.media()).collect();
                    let words = state.words_running;
                    if !busy.is_empty() || words.is_some() {
                        state.dirty_media.extend(busy);
                        state.dirty_media.extend(words);
                        state.dirty_jobs = true;
                    }
                }
                (
                    std::mem::take(&mut state.dirty_media),
                    std::mem::take(&mut state.dirty_jobs),
                )
            };
            if media.is_empty() && !jobs {
                continue;
            }
            let now = self.desk.now();
            for id in media {
                if let Some(m) = now.project.media(id) {
                    self.desk.tell(Event::Media(self.status(m, &now)));
                }
            }
            if jobs {
                self.desk.tell(Event::Jobs(self.jobs(&now)));
            }
        }
    }

    pub fn jobs(&self, now: &Now) -> Vec<Job> {
        let state = self.lock();
        let mut jobs = state.export_jobs.clone();
        let running: HashSet<MediaId> = state.running.iter().map(|w| w.media()).collect();
        let words_running = state.words_running;
        drop(state);
        for media in now
            .project
            .media
            .iter()
            .filter(|m| Path::new(&m.path).exists())
        {
            let failed_here = self
                .lock()
                .failed
                .keys()
                .any(|w| w.media() == media.id && !matches!(w, Work::Sound(..)));
            if !failed_here {
                // Every part has its own line: its own count, and its own time left.
                for part in self.parts(media).into_iter().filter(|p| p.fraction < 1.0) {
                    let state = if running.contains(&media.id)
                        && self.lock().running.iter().any(|w| {
                            w.media() == media.id
                                && std::mem::discriminant(w) == std::mem::discriminant(&part.work)
                        }) {
                        JobState::Running
                    } else {
                        JobState::Waiting
                    };
                    let title = match part.counts {
                        Some((made, total)) => format!(
                            "{} of {}: {made} of {total} {}",
                            part.what, media.name, part.unit
                        ),
                        None => format!("{} of {}", part.what, media.name),
                    };
                    jobs.push(Job {
                        id: JobId(1_000_000 + media.id.0 * 4 + part_number(part.work)),
                        kind: JobKind::GettingReady { media: media.id },
                        title,
                        percent: (part.fraction * 100.0) as u8,
                        seconds_left: if state == JobState::Running {
                            self.seconds_left(part.work, part.fraction)
                        } else {
                            None
                        },
                        state,
                    });
                }
            }
        }
        // One line for each ask for words, the one that is made first at the top.
        let (asks, speed) = {
            let state = self.lock();
            (state.words_asks.clone(), state.words_speed)
        };
        for ask in asks.iter().rev() {
            let Some(media) = now.project.media(ask.media) else {
                continue;
            };
            if self.lock().words_failed.contains_key(&media.id) {
                continue;
            }
            let speech = now.library.speech.get(&media.id);
            let percent = ask_percent(speech, ask);
            let left = speech.map_or(ask.to - ask.from, |s| {
                (ask.to - ask.from) - s.heard_within(Ticks::from_seconds(ask.from), Ticks::from_seconds(ask.to)).seconds()
            });
            let first = asks.iter().rev().find(|a| a.media == ask.media) == Some(ask);
            let state = if words_running == Some(media.id) && first {
                JobState::Running
            } else {
                JobState::Waiting
            };
            jobs.push(Job {
                id: JobId(2_000_000 + ask.id),
                kind: JobKind::Words { media: media.id },
                title: format!(
                    "Getting the words of {}, {} to {}",
                    media.name,
                    editor_core::words::clock(Ticks::from_seconds(ask.from)),
                    editor_core::words::clock(Ticks::from_seconds(ask.to))
                ),
                percent,
                seconds_left: speed
                    .filter(|s| *s > 0.0)
                    .map(|s| (left.max(0.0) / s).ceil() as u32),
                state,
            });
        }
        jobs
    }
}

pub fn make_dir(folder: Option<&Path>) -> Result<(), Refused> {
    let Some(folder) = folder else { return Ok(()) };
    std::fs::create_dir_all(folder).map_err(|e| {
        refused(
            "cannot_write",
            format!("Can't make {}: {e}", folder.display()),
        )
    })
}

/// One of the stretches of the picture pass: where it starts, how long (None: to the end), and the number of its first sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThumbRange {
    pub from_seconds: u32,
    pub seconds: Option<u32>,
    pub first_sheet: u32,
}

/// How many ffmpegs make the sheets of a long video side by side. With the three of the sound pass this
/// is nine programs at most, one thread each.
pub const THUMB_RANGES: u32 = 6;
/// Shorter videos than this are one pass.
const THUMB_SPLIT_FROM: f64 = 600.0;

/// Cut the sheets of a file into stretches of whole sheets, as many as the free memory and the cores allow.
pub fn thumb_ranges(media: &Media) -> Vec<ThumbRange> {
    let (width, height) = media.kind.size().unwrap_or((1280, 720));
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let most = crate::limits::sheet_programs(
        THUMB_RANGES,
        cores,
        crate::limits::free_memory_mb(),
        width,
        height,
    );
    thumb_ranges_with(media, most)
}

/// The same with the number of ffmpegs given.
pub fn thumb_ranges_with(media: &Media, most: u32) -> Vec<ThumbRange> {
    let total = Shared::sheets_total(media);
    let long = matches!(media.kind, MediaKind::Video { .. })
        && media.kind.length().is_some_and(|l| l.seconds() > THUMB_SPLIT_FROM);
    if !long || total < 2 {
        return vec![ThumbRange {
            from_seconds: 0,
            seconds: None,
            first_sheet: 0,
        }];
    }
    let most = most.clamp(1, THUMB_RANGES);
    let each = total.div_ceil(most);
    (0..most)
        .map(|n| n * each)
        .take_while(|first| *first < total)
        .map(|first| ThumbRange {
            from_seconds: first * SHEET_SECONDS,
            seconds: (first + each < total).then_some(each * SHEET_SECONDS),
            first_sheet: first,
        })
        .collect()
}

fn part_number(work: Work) -> u32 {
    match work {
        Work::Audio(_) => 0,
        Work::Thumbs(_) => 1,
        Work::Piece(..) => 2,
        _ => 3,
    }
}

/// Percent of what was asked for that has been listened to.
pub fn ask_percent(speech: Option<&Arc<editor_core::Speech>>, ask: &WordsAsk) -> u8 {
    let (from, to) = (Ticks::from_seconds(ask.from), Ticks::from_seconds(ask.to));
    let Some(speech) = speech else { return 0 };
    let total = (to - from).0.max(1);
    (speech.heard_within(from, to).0 * 100 / total).clamp(0, 100) as u8
}

/// Percent of a file that has been listened to.
pub fn heard_percent(speech: &editor_core::Speech, media: &Media) -> u8 {
    let total = media.kind.length().map_or(1, |l| l.0.max(1));
    let mut spans = speech.heard.clone();
    spans.sort_by_key(|s| s.from);
    let (mut covered, mut upto) = (0i64, 0i64);
    for s in spans {
        let from = s.from.0.max(upto);
        if s.to.0 > from {
            covered += s.to.0 - from;
            upto = s.to.0;
        }
    }
    (covered * 100 / total).clamp(0, 100) as u8
}

/// Read `count` stereo pairs of 16 bit sound from a file of parts, starting at pair `from`. Pairs past
/// the end of the file (the last part is shorter) are silent. None if the file is not there.
fn read_samples(path: &Path, from: u64, count: usize) -> Option<Vec<f32>> {
    use std::io::{Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    let mut bytes = vec![0u8; count * 4];
    let begin = from * 4;
    if begin < size {
        file.seek(SeekFrom::Start(begin)).ok()?;
        let want = bytes.len().min((size - begin) as usize);
        file.read_exact(&mut bytes[..want]).ok()?;
    }
    touch(path);
    Some(
        bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0)
            .collect(),
    )
}

/// The app's own sound effects have no speech: Whisper is not asked to listen to them.
pub(crate) fn is_library_sound(media: &Media, now: &Now) -> bool {
    now.library
        .sounds
        .iter()
        .any(|s| s.media.fingerprint == media.fingerprint)
}

/// A sound file this short is a sound effect, a click or a boop. Nobody speaks in it, and listening
/// to it would only fail where the speech model is missing.
pub(crate) fn is_short_sound(media: &Media) -> bool {
    matches!(&media.kind, MediaKind::Sound { length } if length.seconds() <= SOUND_EFFECT_SECONDS)
}

const SOUND_EFFECT_SECONDS: f64 = 8.0;

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::Rate;

    fn video(seconds: f64) -> Media {
        Media {
            id: MediaId(2),
            name: "stream.mp4".into(),
            path: "stream.mp4".into(),
            fingerprint: "x".into(),
            kind: MediaKind::Video {
                length: Ticks::from_seconds(seconds),
                rate: Rate::THIRTY,
                width: 1280,
                height: 720,
                has_sound: true,
            },
            word_fixes: Vec::new(),
        }
    }

    #[test]
    fn a_short_video_is_one_picture_pass_and_a_long_one_is_side_by_side_ranges() {
        assert_eq!(thumb_ranges_with(&video(300.0), 6).len(), 1);
        // The 8 h 35 min stream: 309 sheets, six ranges that meet exactly and are numbered over the file.
        let media = video(30_898.944);
        assert_eq!(Shared::sheets_total(&media), 309);
        let ranges = thumb_ranges_with(&media, THUMB_RANGES);
        assert_eq!(ranges.len(), THUMB_RANGES as usize);
        assert_eq!(ranges[0].first_sheet, 0);
        for pair in ranges.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            assert_eq!(a.from_seconds + a.seconds.expect("a length"), b.from_seconds);
            assert_eq!(b.first_sheet * SHEET_SECONDS, b.from_seconds);
        }
        assert_eq!(ranges.last().expect("last").seconds, None);
    }

    #[test]
    fn low_memory_makes_the_sheets_in_one_piece() {
        let media = video(30_898.944);
        assert_eq!(thumb_ranges_with(&media, 1).len(), 1);
        assert_eq!(thumb_ranges_with(&media, 1)[0].seconds, None);
        // The number asked for is what is made, up to the most there is.
        assert_eq!(thumb_ranges_with(&media, 3).len(), 3);
        assert_eq!(thumb_ranges_with(&media, 50).len(), THUMB_RANGES as usize);
        let mut low = crate::limits::sheet_programs(THUMB_RANGES, 20, Some(300), 1280, 720);
        assert_eq!(low, 1);
        low = crate::limits::sheet_programs(THUMB_RANGES, 20, Some(32_000), 1280, 720);
        assert_eq!(thumb_ranges_with(&media, low).len(), 6);
    }

    #[test]
    fn ranges_never_leave_a_sheet_out_or_make_one_twice() {
        for length in [601.0, 999.0, 1250.0, 5000.0, 31_000.0] {
            let media = video(length);
            let total = Shared::sheets_total(&media);
            let ranges = thumb_ranges_with(&media, THUMB_RANGES);
            let mut next = 0;
            for r in &ranges {
                assert_eq!(r.first_sheet, next, "{length}");
                next = match r.seconds {
                    Some(s) => r.first_sheet + s / SHEET_SECONDS,
                    None => total,
                };
            }
            assert_eq!(next, total, "{length}");
        }
    }
}
