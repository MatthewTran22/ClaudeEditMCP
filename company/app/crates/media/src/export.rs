//! Export: ffmpeg decodes, we draw (`render.rs`), ffmpeg encodes. Sound comes from the mixer of the
//! playback crate and is made -14 LUFS without clipping.
//!
//! A video is written under a temporary name, its length is checked, and only then it gets its real
//! name. A file that is already there is never overwritten.

use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::sync_channel;
use std::time::Instant;

use editor_core::layers::layers_at_in;
use editor_core::{
    Frames, MediaId, Refused, Ticks, Timeline, captions::captions, lay_out, refused,
};
use editor_messages::{ExportOrder, ExportSize, Job, JobId, JobKind, JobState};
use editor_playback::sound::{SoundFiles, mix, samples_between};

use crate::audio::{self, Meter};
use crate::cache::GIGABYTE;
use crate::render::Renderer;
use crate::work::{ExportJob, Shared};

/// An export stops when less than this is free on the disk. A test can set EDITOR_LOWEST_FREE_MB.
fn lowest_free() -> u64 {
    std::env::var("EDITOR_LOWEST_FREE_MB")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map_or(GIGABYTE, |mb| mb * 1_000_000)
}

/// Sound for the mixer that makes what is missing at once, since an export can wait.
struct ExportSound(Arc<Shared>);

impl SoundFiles for ExportSound {
    fn read(&self, media: MediaId, from: Ticks, samples: usize) -> Option<Vec<f32>> {
        // A file that cannot be read is silent: the picture side says what is wrong with it.
        Some(
            self.0
                .read_sound(media, from, samples, true)
                .unwrap_or_else(|| vec![0.0; samples * 2]),
        )
    }
}

/// About one second of frames: the size of the pieces the sound is mixed in.
fn block_frames(rate: editor_core::Rate) -> i64 {
    (rate.frames / rate.seconds).max(1)
}

/// Mix frames `from` to `to` of the edit one block after another and hand each block, with the frame it
/// starts at, to `each`. The blocks start where `mix` itself starts them and have the length
/// `samples_between` gives, so together they are exactly one single `mix` call.
fn mix_in_blocks(
    project: &editor_core::Project,
    library: &editor_core::Library,
    t: &Timeline,
    layout: &editor_core::Layout,
    files: &dyn SoundFiles,
    (from, to): (i64, i64),
    each: &mut dyn FnMut(Frames, Vec<f32>) -> Result<(), Refused>,
) -> Result<(), Refused> {
    let mut f = from;
    while f < to {
        let upto = (f + block_frames(t.rate)).min(to);
        let samples = samples_between(Frames(f), Frames(upto), t.rate);
        each(
            Frames(f),
            mix(project, library, t, layout, files, Frames(f), samples),
        )?;
        f = upto;
    }
    Ok(())
}

impl Shared {
    /// Make jobs for the timelines of an order. The first job is given back.
    pub fn start_export(&self, order: &ExportOrder) -> Result<JobId, Refused> {
        if order.timelines.is_empty() {
            return Err(refused("nothing_to_export", "Say which edit to export."));
        }
        let then = self.desk.now();
        for id in &order.timelines {
            let t = then.project.timeline(*id).ok_or_else(|| {
                refused("no_such_timeline", format!("There is no edit t{}.", id.0))
            })?;
            let length = lay_out(t).length.0;
            if length <= 0 {
                return Err(refused(
                    "empty_edit",
                    format!("{} has nothing in it yet.", t.name),
                ));
            }
            if let Some(part) = order.stretch
                && (part.from.0 < 0 || part.to.0 > length || part.from.0 >= part.to.0)
            {
                return Err(refused(
                    "bad_stretch",
                    format!(
                        "{} is {length} frames long, so frames {} to {} are not part of it.",
                        t.name, part.from.0, part.to.0
                    ),
                ));
            }
        }
        let folder = self.output_folder(order)?;
        let mut order = order.clone();
        order.folder = folder.to_string_lossy().to_string();
        let mut state = self.lock();
        let mut first = None;
        for id in &order.timelines {
            state.next_job += 1;
            let job = JobId(state.next_job);
            first.get_or_insert(job);
            let name = then
                .project
                .timeline(*id)
                .map(|t| t.name.clone())
                .unwrap_or_default();
            state.export_jobs.push(Job {
                id: job,
                kind: JobKind::Export { timeline: *id },
                title: format!("Exporting {name}"),
                percent: 0,
                seconds_left: None,
                state: JobState::Waiting,
            });
            state.exports.push_back(ExportJob {
                id: job,
                timeline: *id,
                order: order.clone(),
                several: order.timelines.len() > 1,
                preview: None,
                then: then_clone(&then),
            });
        }
        state.dirty_jobs = true;
        drop(state);
        self.wake.notify_all();
        first.ok_or_else(|| refused("nothing_to_export", "Nothing to export."))
    }

    fn output_folder(&self, order: &ExportOrder) -> Result<PathBuf, Refused> {
        let folder = if order.folder.trim().is_empty() {
            self.desk.folder().join("exports")
        } else {
            PathBuf::from(&order.folder)
        };
        std::fs::create_dir_all(&folder).map_err(|e| {
            refused(
                "cannot_write",
                format!("Can't use the folder {}: {e}", folder.display()),
            )
        })?;
        // Leftovers of a run that was killed.
        crate::leftovers::sweep(&folder);
        Ok(folder)
    }

    pub fn export_thread(self: &Arc<Self>) {
        // A run that was killed leaves big work folders; clear them when we start.
        crate::leftovers::sweep(&self.desk.folder().join("exports"));
        while !self.stopping() {
            let next = {
                let mut state = self.lock();
                if self.paused.load(Ordering::SeqCst) {
                    None
                } else {
                    state.exports.pop_front()
                }
            };
            let Some(job) = next else {
                let state = self.lock();
                let _ = self
                    .wake
                    .wait_timeout(state, std::time::Duration::from_millis(300));
                continue;
            };
            self.set_job(job.id, |j| j.state = JobState::Running);
            let started = Instant::now();
            let result = self.export_one(&job, started);
            // Stopped by the person or by Claude, or the app was closing: never "Failed". The error the
            // stopped work gives (an encoder whose pipe closed, a mixer that was told to stop) does not matter.
            let cancelled = self.cancelled(job.id)
                || matches!(&result, Err(problem) if problem.code == "cancelled");
            self.set_job(job.id, |j| {
                j.seconds_left = None;
                match &result {
                    Ok((file, length)) => {
                        j.percent = 100;
                        j.state = JobState::Done {
                            file: Some(file.to_string_lossy().to_string()),
                            length: Some(*length),
                        };
                    }
                    Err(_) if cancelled => j.state = JobState::Cancelled,
                    Err(problem) => {
                        j.state = JobState::Failed {
                            message: shorten_failure(&problem.message),
                        }
                    }
                }
            });
            self.changed.notify_all();
        }
    }

    pub fn set_job(&self, id: JobId, change: impl FnOnce(&mut Job)) {
        let mut state = self.lock();
        if let Some(job) = state.export_jobs.iter_mut().find(|j| j.id == id) {
            change(job);
        }
        state.dirty_jobs = true;
    }

    pub fn progress(&self, job: JobId, done: f64, started: Instant) {
        if self.preview_progress(job, done) {
            return;
        }
        let left = if done > 0.02 {
            Some((started.elapsed().as_secs_f64() * (1.0 - done) / done) as u32)
        } else {
            None
        };
        self.set_job(job, |j| {
            j.percent = (done * 100.0).clamp(0.0, 99.0) as u8;
            j.seconds_left = left;
        });
    }

    fn cancelled(&self, job: JobId) -> bool {
        self.lock().cancelled.contains(&job) || self.stopping()
    }

    pub fn export_one(
        self: &Arc<Self>,
        job: &ExportJob,
        started: Instant,
    ) -> Result<(PathBuf, Ticks), Refused> {
        let project = job.then.project.clone();
        let t: Arc<Timeline> = project
            .timeline(job.timeline)
            .cloned()
            .ok_or_else(|| refused("no_such_timeline", "That edit is gone."))?;
        let layout = lay_out(&t);
        let words = captions(&project, &job.then.library, &t, &layout);
        let (width, height) = output_size(&project, &t, job.order.size, job.order.upscale);
        let skipped = self.check_files(&project, &t, job.order.without_missing)?;
        let folder = PathBuf::from(&job.order.folder);
        let work = folder.join(format!(".making-{}-{}", std::process::id(), job.id.0));
        std::fs::create_dir_all(&work)
            .map_err(|e| refused("cannot_write", format!("Can't make a work folder: {e}")))?;
        let result = self.export_into(
            job,
            &work,
            started,
            (&t, &layout, &words),
            (width, height),
            &skipped,
        );
        // Whatever happened, the work folder goes.
        let _ = std::fs::remove_dir_all(&work);
        result
    }

    /// Files used in the edit that are not there. Refuses, or names them to be left black.
    fn check_files(
        &self,
        project: &editor_core::Project,
        t: &Timeline,
        leave_black: bool,
    ) -> Result<Vec<MediaId>, Refused> {
        let used = t
            .main
            .iter()
            .filter(|c| c.is_live())
            .filter_map(|c| c.media())
            .chain(t.items.iter().filter_map(|i| i.what.media()));
        let mut missing: Vec<MediaId> = used
            .filter(|id| {
                project.media(*id).is_some_and(|m| {
                    !Path::new(&m.path).exists() || crate::probe::content_changed(m)
                })
            })
            .collect();
        missing.sort();
        missing.dedup();
        if missing.is_empty() || leave_black {
            return Ok(missing);
        }
        // A file that was overwritten after import would show other pictures than the ones that were cut.
        let (changed, gone): (Vec<MediaId>, Vec<MediaId>) = missing.iter().partition(|id| {
            project
                .media(**id)
                .is_some_and(|m| Path::new(&m.path).exists())
        });
        let names = |ids: &[MediaId]| -> String {
            ids.iter()
                .filter_map(|id| project.media(*id).map(|m| m.name.clone()))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut text = String::new();
        if !gone.is_empty() {
            text += &format!("These files are not where they were: {}. ", names(&gone));
        }
        if !changed.is_empty() {
            text += &format!(
                "These files were changed after they were imported: {}. ",
                names(&changed)
            );
        }
        text += "Find them again, or export with those parts left black.";
        Err(refused("missing_files", text))
    }

    fn export_into(
        self: &Arc<Self>,
        job: &ExportJob,
        work: &Path,
        started: Instant,
        parts: (
            &Arc<Timeline>,
            &editor_core::Layout,
            &[editor_core::captions::Caption],
        ),
        size: (u32, u32),
        skipped: &[MediaId],
    ) -> Result<(PathBuf, Ticks), Refused> {
        let (t, layout, words) = parts;
        let (width, height) = size;
        let project = job.then.project.clone();
        // A stretch past the end (the edit got shorter since the order) is cut to what is there.
        let range = range_of(&job.order, layout.length.0);
        let (begin, end) = range;
        let total = end - begin;
        let encoder = self.encoder()?;
        let folder = PathBuf::from(&job.order.folder);
        self.check_disk(&folder, total, t.rate, width, height)?;

        // 1. Sound: mixed to a file, measured, then turned to -14 LUFS and limited.
        let final_sound = work.join("sound.f32");
        self.make_sound(job, work, &final_sound, parts, range, started)?;

        // 2. Pictures, drawn and sent to the encoder.
        let temp = work.join("video.mp4");
        let mut command = self.tools.ffmpeg_pipe();
        command.args([
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgba",
            "-video_size",
            &format!("{width}x{height}"),
            "-framerate",
            &format!("{}/{}", t.rate.frames, t.rate.seconds),
            "-i",
            "-",
        ]);
        command
            .args(["-f", "f32le", "-ar", "48000", "-ac", "2", "-i"])
            .arg(&final_sound);
        command.args([
            "-map",
            "0:v",
            "-map",
            "1:a",
            "-vf",
            "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
            "-c:v",
            encoder,
        ]);
        if encoder == "h264_nvenc" {
            command.args([
                "-preset",
                "p4",
                "-rc",
                "vbr",
                "-cq",
                "21",
                "-b:v",
                "0",
                "-profile:v",
                "high",
            ]);
        } else {
            command.args([
                "-b:v",
                &format!(
                    "{}k",
                    (u64::from(width) * u64::from(height) * 5 / 1000).max(2000)
                ),
            ]);
        }
        command
            .args([
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-c:a",
                "aac",
                "-b:a",
                "192k",
                "-movflags",
                "+faststart",
                "-f",
                "mp4",
            ])
            .arg(&temp);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = self.procs.spawn(&mut command)?;
        let process = child.id();
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| refused("encoder", "No pipe to ffmpeg."))?;
        let mut errors = child.stderr.take();
        let said = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = errors.as_mut().map(|e| e.read_to_string(&mut text));
            text
        });
        let (send, receive) = sync_channel::<Vec<u8>>(4);
        let writer = std::thread::spawn(move || {
            let mut out = BufWriter::with_capacity(1 << 20, stdin);
            for frame in receive {
                if out.write_all(&frame).is_err() {
                    return false;
                }
            }
            out.flush().is_ok()
        });

        let mut renderer = Renderer::new(self.clone(), project.clone(), t.rate, width, height);
        let mut soon = Vec::new();
        let mut drawn = Ok(());
        let (mut drawing, mut sending) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
        for f in begin..end {
            if self.cancelled(job.id) {
                drawn = Err(refused("cancelled", "Export stopped."));
                break;
            }
            if self.paused.load(Ordering::SeqCst) && !self.cancelled(job.id) {
                // Paused by the person: wait here with the decoders ready, and say so.
                self.set_job(job.id, |j| j.state = JobState::Paused);
                while self.paused.load(Ordering::SeqCst) && !self.cancelled(job.id) {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                self.set_job(job.id, |j| j.state = JobState::Running);
            }
            if (f - begin) % 5 == 0 {
                soon = layers_at_in(
                    &project,
                    Some(&job.then.library),
                    t,
                    layout,
                    words,
                    Frames((f + 20).min(end - 1)),
                );
                if (f - begin) % 60 == 0 {
                    self.progress(
                        job.id,
                        0.1 + 0.9 * (f - begin) as f64 / total as f64,
                        started,
                    );
                    if free_space(&folder) < lowest_free() {
                        drawn = Err(refused(
                            "disk_full",
                            "The disk is almost full, so the export was stopped. Free some space and try again.",
                        ));
                        break;
                    }
                }
            }
            let mut layers =
                layers_at_in(&project, Some(&job.then.library), t, layout, words, Frames(f));
            layers.retain(|l| !uses(&l.paint, skipped));
            let began = Instant::now();
            let step = renderer.prepare_and_draw(&layers, &soon);
            drawing += began.elapsed();
            match step {
                Ok(picture) => {
                    let began = Instant::now();
                    let sent = send.send(picture.take());
                    sending += began.elapsed();
                    if sent.is_err() {
                        drawn = Err(refused("encoder", "The encoder stopped early."));
                        break;
                    }
                }
                Err(problem) => {
                    drawn = Err(problem);
                    break;
                }
            }
        }
        if std::env::var_os("EDITOR_TRACE").is_some() {
            eprintln!(
                "export {width}x{height}: {total} frames, drawing {:.1} s (of which waiting for decoders {:.1} s), waiting for the encoder {:.1} s",
                drawing.as_secs_f64(),
                crate::render::WAITED.swap(0, Ordering::Relaxed) as f64 / 1e6,
                sending.as_secs_f64()
            );
        }
        drop(renderer);
        drop(send);
        if drawn.is_err() {
            crate::procs::kill(process);
        }
        let wrote = writer.join().unwrap_or(false);
        let status = child.wait();
        self.procs.finished(process);
        let said = said.join().unwrap_or_default();
        // The encoder's own last words say why it stopped (a full card, a refused size). They were thrown
        // away, so a failure at 47% could not be told from anything else.
        if let Err(problem) = &drawn
            && problem.code == "encoder"
        {
            drawn = Err(refused(
                "encoder",
                format!(
                    "The encoder stopped early{}: {}",
                    status
                        .as_ref()
                        .ok()
                        .and_then(|s| s.code())
                        .map_or(String::new(), |c| format!(" (exit {c})")),
                    crate::procs::last_lines(&said)
                ),
            ));
        }
        drawn?;
        if !wrote || !status.map(|s| s.success()).unwrap_or(false) {
            return Err(refused(
                "encoder",
                format!(
                    "ffmpeg could not write the video: {}",
                    crate::procs::last_lines(&said)
                ),
            ));
        }

        // 3. Is it as long as it should be? Only then it gets its name.
        self.check_length(&temp, total, t.rate)?;
        let name = if job.several {
            t.name.clone()
        } else {
            job.order.name.clone()
        };
        let name = if name.trim().is_empty() {
            t.name.clone()
        } else {
            name
        };
        // A preview has the name its fingerprint gives it: the same one again is the same video.
        let target = match &job.preview {
            Some(key) => folder.join(format!("{key}.mp4")),
            None => free_name(&folder, &name)?,
        };
        std::fs::rename(&temp, &target).map_err(|e| {
            refused(
                "cannot_write",
                format!("Can't put the video in {}: {e}", folder.display()),
            )
        })?;
        Ok((target, Ticks::from_seconds(Frames(total).seconds(t.rate))))
    }

    fn make_sound(
        self: &Arc<Self>,
        job: &ExportJob,
        work: &Path,
        out: &Path,
        parts: (
            &Arc<Timeline>,
            &editor_core::Layout,
            &[editor_core::captions::Caption],
        ),
        (begin, end): (i64, i64),
        started: Instant,
    ) -> Result<(), Refused> {
        let (t, layout, _) = parts;
        let total = end - begin;
        let files = ExportSound(self.clone());
        let failed =
            |e: std::io::Error| refused("cannot_write", format!("Can't write the sound: {e}"));
        let raw = work.join("mixed.f32");
        let mut meter = Meter::default();
        {
            let mut file = BufWriter::new(std::fs::File::create(&raw).map_err(failed)?);
            mix_in_blocks(
                &job.then.project,
                &job.then.library,
                t,
                layout,
                &files,
                (begin, end),
                &mut |from, block| {
                    if self.cancelled(job.id) {
                        return Err(refused("cancelled", "Export stopped."));
                    }
                    for pair in block.as_chunks::<2>().0.iter() {
                        meter.add(pair[0], pair[1]);
                    }
                    file.write_all(
                        &block
                            .iter()
                            .flat_map(|v| v.to_le_bytes())
                            .collect::<Vec<u8>>(),
                    )
                    .map_err(failed)?;
                    let done = from.0 - begin + block_frames(t.rate);
                    if done % (block_frames(t.rate) * 20) == 0 {
                        self.progress(job.id, 0.1 * done as f64 / total as f64, started);
                    }
                    Ok(())
                },
            )?;
            file.flush().map_err(failed)?;
        }
        let gain = audio::gain_for(meter.loudness());
        limit_file(&raw, out, gain)?;
        let _ = std::fs::remove_file(&raw);
        Ok(())
    }

    fn check_disk(
        &self,
        folder: &Path,
        frames: i64,
        rate: editor_core::Rate,
        width: u32,
        height: u32,
    ) -> Result<(), Refused> {
        let seconds = Frames(frames).seconds(rate);
        // A generous guess at the file, and the sound and temporary files beside it.
        let need = (seconds
            * (f64::from(width) * f64::from(height) * 4.0 / 1000.0 * 100.0 + 400_000.0))
            as u64
            + 2 * (seconds * 384_000.0) as u64;
        let free = free_space(folder);
        if free < lowest_free() + need {
            return Err(refused(
                "disk_full",
                format!(
                    "There is not enough room on the disk: about {} MB free, and this needs about {} MB more than that to stay safe.",
                    free / 1_000_000,
                    (lowest_free() + need) / 1_000_000
                ),
            ));
        }
        Ok(())
    }

    /// The file has the right number of pictures and the right length.
    fn check_length(
        &self,
        file: &Path,
        frames: i64,
        rate: editor_core::Rate,
    ) -> Result<(), Refused> {
        let mut command = self.tools.ffprobe();
        command
            .args([
                "-v",
                "error",
                "-count_packets",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=nb_read_packets:format=duration",
                "-of",
                "json",
            ])
            .arg(file);
        let out = self.procs.run_ok(command)?;
        let seen: serde_json::Value = serde_json::from_slice(&out).map_err(|e| {
            refused(
                "check_failed",
                format!("Can't read the finished video: {e}"),
            )
        })?;
        let count: i64 = seen["streams"][0]["nb_read_packets"]
            .as_str()
            .and_then(|n| n.parse().ok())
            .unwrap_or(-1);
        let length: f64 = seen["format"]["duration"]
            .as_str()
            .and_then(|n| n.parse().ok())
            .unwrap_or(-1.0);
        let wanted = Frames(frames).seconds(rate);
        if count != frames || (length - wanted).abs() > 0.15 {
            return Err(refused(
                "wrong_length",
                format!(
                    "The video came out wrong: {count} pictures and {length:.2} seconds instead of {frames} and {wanted:.2}. Nothing was saved."
                ),
            ));
        }
        Ok(())
    }
}

impl Renderer {
    /// Starts decoders for what comes soon, then draws this frame.
    pub fn prepare_and_draw(
        &mut self,
        now: &[editor_core::layers::Layer],
        soon: &[editor_core::layers::Layer],
    ) -> Result<tiny_skia::Pixmap, Refused> {
        self.prepare(now, soon);
        self.draw(now)
    }
}

/// The frames of the edit that an order makes a video of.
fn range_of(order: &ExportOrder, length: i64) -> (i64, i64) {
    match order.stretch {
        Some(part) => (part.from.0.max(0), part.to.0.min(length)),
        None => (0, length),
    }
}

pub fn then_clone(now: &editor_desk::Now) -> editor_desk::Now {
    editor_desk::Now {
        project: now.project.clone(),
        library: now.library.clone(),
        version: now.version,
        step: now.step,
    }
}

fn uses(paint: &editor_core::layers::Paint, skipped: &[MediaId]) -> bool {
    use editor_core::layers::Paint;
    match paint {
        Paint::Video { media, .. }
        | Paint::Frozen { media, .. }
        | Paint::Image { media }
        | Paint::Loop { media, .. } => skipped.contains(media),
        _ => false,
    }
}

/// The size of the finished video, even in both directions.
pub fn output_size(
    project: &editor_core::Project,
    t: &Timeline,
    size: ExportSize,
    upscale: bool,
) -> (u32, u32) {
    // The footage that fills most of the edit (by time used), not the first clip.
    let mut used: Vec<(editor_core::MediaId, i64)> = Vec::new();
    for clip in t.main.iter().filter(|c| c.is_live()) {
        let Some(id) = clip.media() else { continue };
        match used.iter_mut().find(|u| u.0 == id) {
            Some(u) => u.1 += clip.length.0,
            None => used.push((id, clip.length.0)),
        }
    }
    let footage = used
        .iter()
        .max_by_key(|u| u.1)
        .and_then(|u| project.media(u.0))
        .and_then(|m| m.kind.size());
    let short = match size {
        ExportSize::Preview => 360,
        ExportSize::P720 => 720,
        ExportSize::P1080 => 1080,
        ExportSize::SameAsVideo => footage.map_or(1080, |(w, h)| w.min(h).clamp(360, 2160)),
    };
    let ratio = t.shape.ratio();
    let (mut w, mut h) = if ratio >= 1.0 {
        ((short as f32 * ratio).round(), short as f32)
    } else {
        (short as f32, (short as f32 / ratio).round())
    };
    // 1080p and 720p are a most: a picture is not stretched past the footage that fills it, unless asked.
    if !upscale
        && let Some((fw, fh)) = footage
        && !matches!(size, ExportSize::Preview)
    {
        let scale = (w / fw as f32).max(h / fh as f32);
        if scale > 1.0 {
            (w, h) = (w / scale, h / scale);
        }
    }
    let (w, h) = (w.round() as u32, h.round() as u32);
    ((w.max(2) + 1) & !1, (h.max(2) + 1) & !1)
}

pub fn free_space(folder: &Path) -> u64 {
    fs4::available_space(folder).unwrap_or(u64::MAX)
}

/// A name longer than this is cut, so a path stays under what Windows allows.
const MOST_LETTERS_IN_NAME: usize = 100;

/// `name.mp4`, or `name 2.mp4` if that is taken. A file is never replaced.
pub fn free_name(folder: &Path, name: &str) -> Result<PathBuf, Refused> {
    let clean: String = name
        .chars()
        .map(|c| {
            if r#"<>:"/\|?*"#.contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    // Windows refuses long names (and the folder path counts too), so keep well under the limit.
    let clean: String = clean.chars().take(MOST_LETTERS_IN_NAME).collect();
    let clean = clean.trim().trim_end_matches('.');
    let clean = if clean.is_empty() { "Edit" } else { clean };
    for n in 1..1000 {
        let file = if n == 1 {
            format!("{clean}.mp4")
        } else {
            format!("{clean} {n}.mp4")
        };
        if !folder.join(&file).exists() {
            return Ok(folder.join(file));
        }
    }
    Err(refused("cannot_write", "Too many files with that name."))
}

/// Apply the gain and the limiter to a file of 32 bit stereo, in blocks, with a little of the next
/// block's sound on each side so that the limiter sees peaks coming across a join.
fn limit_file(from: &Path, to: &Path, gain: f32) -> Result<(), Refused> {
    let failed = |e: std::io::Error| refused("cannot_write", format!("Can't write the sound: {e}"));
    let mut input = std::fs::File::open(from).map_err(failed)?;
    let pairs = input.metadata().map_err(failed)?.len() / 8;
    let mut out = BufWriter::new(std::fs::File::create(to).map_err(failed)?);
    const BLOCK: u64 = 48_000 * 10;
    let context = (audio::LOOKAHEAD * 3) as u64;
    let mut at = 0;
    while at < pairs {
        let end = (at + BLOCK).min(pairs);
        let (a, b) = (at.saturating_sub(context), (end + context).min(pairs));
        input.seek(SeekFrom::Start(a * 8)).map_err(failed)?;
        let mut bytes = vec![0u8; ((b - a) * 8) as usize];
        input.read_exact(&mut bytes).map_err(failed)?;
        let mut samples: Vec<f32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        audio::limit(&mut samples, gain);
        let keep = &samples[((at - a) * 2) as usize..((end - a) * 2) as usize];
        out.write_all(
            &keep
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<u8>>(),
        )
        .map_err(failed)?;
        at = end;
    }
    out.flush().map_err(failed)
}

/// The most letters a failed job keeps. The job list goes to every page and to Claude, so a huge message
/// (a caption of a million letters that could not be drawn) must not ride along with it.
const MOST_LETTERS_IN_FAILURE: usize = 300;

/// Cuts a failure message to a size the pages and Claude can carry.
fn shorten_failure(message: &str) -> String {
    if message.chars().count() <= MOST_LETTERS_IN_FAILURE {
        return message.to_string();
    }
    let kept: String = message.chars().take(MOST_LETTERS_IN_FAILURE).collect();
    format!("{kept} ...")
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::Shape;

    fn footage(id: u32, width: u32, height: u32) -> Arc<Media> {
        Arc::new(Media {
            id: MediaId(id),
            name: format!("m{id}.mp4"),
            path: String::new(),
            fingerprint: String::new(),
            kind: MediaKind::Video {
                length: Ticks::from_seconds(600.0),
                rate: Rate::THIRTY,
                width,
                height,
                has_sound: true,
            },
            word_fixes: Vec::new(),
        })
    }

    /// An edit of clips `(file, seconds)` of files of these sizes.
    fn edit(files: &[(u32, u32)], clips: &[(u32, f64)]) -> (Project, Timeline) {
        let mut project = Project::new("t");
        for (i, (w, h)) in files.iter().enumerate() {
            project.media.push(footage(i as u32 + 1, *w, *h));
        }
        let mut t = Timeline::new(editor_core::TimelineId(1), "Edit");
        for (n, (file, seconds)) in clips.iter().enumerate() {
            t.main.push(Clip::new(
                ClipId(n as u32 + 1),
                Source::Media(MediaId(*file)),
                Ticks::ZERO,
                Frames((*seconds * 30.0) as i64),
            ));
        }
        (project, t)
    }

    #[test]
    fn the_sizes_1080p_and_720p_are_a_most_never_more_than_the_footage() {
        let (project, t) = edit(&[(1280, 720)], &[(1, 10.0)]);
        assert_eq!(output_size(&project, &t, ExportSize::P1080, false), (1280, 720));
        assert_eq!(output_size(&project, &t, ExportSize::P720, false), (1280, 720));
        // Asked for, it goes above.
        assert_eq!(output_size(&project, &t, ExportSize::P1080, true), (1920, 1080));
        // Bigger footage gives the size asked for, and no more.
        let (project, t) = edit(&[(3840, 2160)], &[(1, 10.0)]);
        assert_eq!(output_size(&project, &t, ExportSize::P1080, false), (1920, 1080));
        assert_eq!(output_size(&project, &t, ExportSize::P720, false), (1280, 720));
        assert_eq!(output_size(&project, &t, ExportSize::SameAsVideo, false), (3840, 2160));
        // The small preview is what it says.
        assert_eq!(output_size(&project, &t, ExportSize::Preview, false), (640, 360));
    }

    #[test]
    fn the_size_follows_the_footage_that_fills_most_of_the_edit() {
        // A short clip of a small file comes first; most of the time is a big file.
        let (project, t) = edit(&[(640, 360), (1920, 1080)], &[(1, 1.0), (2, 10.0)]);
        assert_eq!(output_size(&project, &t, ExportSize::SameAsVideo, false), (1920, 1080));
        assert_eq!(output_size(&project, &t, ExportSize::P1080, false), (1920, 1080));
        // The other way round: the small file is most of it.
        let (project, t) = edit(&[(640, 360), (1920, 1080)], &[(1, 10.0), (2, 1.0)]);
        assert_eq!(output_size(&project, &t, ExportSize::P1080, false), (640, 360));
    }

    #[test]
    fn a_tall_edit_of_wide_footage_is_not_stretched_either() {
        let (project, mut t) = edit(&[(1280, 720)], &[(1, 10.0)]);
        t.shape = Shape::Tall;
        let (w, h) = output_size(&project, &t, ExportSize::P1080, false);
        // The footage is 720 high, and fills the tall frame by its height.
        assert_eq!(h, 720, "{w}x{h}");
        assert_eq!(w, 406);
    }
    use editor_core::{Clip, ClipId, Library, Media, MediaKind, Project, Rate, Source, TimelineId};

    #[test]
    fn a_huge_failure_message_is_cut_before_it_reaches_the_pages() {
        let short = shorten_failure(&"x".repeat(1_000_000));
        assert!(
            short.chars().count() <= MOST_LETTERS_IN_FAILURE + 4,
            "{}",
            short.len()
        );
        assert_eq!(
            shorten_failure("No room on the disk"),
            "No room on the disk"
        );
    }

    #[test]
    fn a_very_long_name_is_cut_short_enough_for_windows() {
        let target = free_name(&std::env::temp_dir(), &"a".repeat(400)).expect("name");
        let file = target
            .file_name()
            .expect("file")
            .to_string_lossy()
            .to_string();
        assert!(file.chars().count() <= MOST_LETTERS_IN_NAME + 6, "{file}");
        assert!(file.ends_with(".mp4"));
    }

    /// A tone that is the same whichever way it is asked for.
    struct Tone;

    impl SoundFiles for Tone {
        fn read(&self, _media: MediaId, from: Ticks, samples: usize) -> Option<Vec<f32>> {
            let first = from.0 / 14_700;
            let mut out = Vec::with_capacity(samples * 2);
            for i in 0..samples as i64 {
                let v = 0.5
                    * (2.0 * std::f32::consts::PI * 440.0 * ((first + i) as f32 / 48_000.0)).sin();
                out.push(v);
                out.push(v);
            }
            Some(out)
        }
    }

    #[test]
    fn blocks_at_29_97_fps_join_to_exactly_one_mix() {
        let mut project = Project::new("t");
        let kind = MediaKind::Video {
            length: Ticks::from_seconds(100.0),
            rate: Rate {
                frames: 30_000,
                seconds: 1_001,
            },
            width: 640,
            height: 360,
            has_sound: true,
        };
        project.media = vec![Arc::new(Media {
            id: MediaId(1),
            name: "m".into(),
            path: String::new(),
            fingerprint: "f".into(),
            kind,
            word_fixes: Vec::new(),
        })];
        let mut t = Timeline::new(TimelineId(1), "e");
        t.rate = Rate {
            frames: 30_000,
            seconds: 1_001,
        };
        t.even_loudness = false;
        // Odd lengths, so the block joins fall at awkward places.
        t.main = vec![
            Clip::new(
                ClipId(1),
                Source::Media(MediaId(1)),
                Ticks::from_seconds(3.0),
                Frames(101),
            ),
            Clip::new(
                ClipId(2),
                Source::Media(MediaId(1)),
                Ticks::from_seconds(20.0),
                Frames(97),
            ),
        ];
        let library = Library::default();
        let layout = lay_out(&t);
        let mut joined: Vec<f32> = Vec::new();
        mix_in_blocks(
            &project,
            &library,
            &t,
            &layout,
            &Tone,
            (0, layout.length.0),
            &mut |_, block| {
                joined.extend(block);
                Ok(())
            },
        )
        .unwrap();
        let whole = mix(
            &project,
            &library,
            &t,
            &layout,
            &Tone,
            Frames(0),
            samples_between(Frames(0), layout.length, t.rate),
        );
        assert_eq!(joined.len(), whole.len());
        assert!(
            joined.iter().any(|v| v.abs() > 0.1),
            "the test needs sound in it"
        );
        assert!(joined == whole, "blocks differ from one mix");
    }
}
