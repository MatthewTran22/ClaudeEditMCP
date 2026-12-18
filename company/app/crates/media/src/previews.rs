//! Previews: a small video of one slice, or of the whole edit, to be watched in the app. Made with the
//! export code, on a thread of their own so that a long export never makes the person wait.
//!
//! A preview is kept in `cache/previews/<key>.mp4`. The key is a fingerprint of everything that shows in
//! its stretch, counted from the stretch's own start: the same slice is never made twice, also after it
//! moved, and one that changed gets a new key, so an old video is never shown as the new one. The
//! cache's limit counts them and removes the oldest first, and they are not listed as finished videos.

use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use editor_core::layers::layers_at_in;
use editor_core::{
    Anchor, End, Frames, Library, Project, Refused, SliceId, Source, Timeline, TimelineId,
    captions::captions, lay_out, refused,
};
use editor_messages::{Event, ExportOrder, ExportSize, JobId, Preview, PreviewState, Stretch};

use crate::MediaRoom;
use crate::cache::touch;
use crate::export::output_size;
use crate::leftovers;
use crate::work::{ExportJob, Shared};

/// Raised when the way previews are made changes, so old ones are not taken for new.
const SETTINGS: u32 = 1;

impl MediaRoom {
    /// Starts a small preview of one slice, or of the whole edit, or finds it in the cache. Answers at
    /// once; `Event::Preview` follows as it gets ready.
    pub fn preview(
        &self,
        timeline: TimelineId,
        slice: Option<SliceId>,
    ) -> Result<Preview, Refused> {
        self.shared.start_preview(timeline, slice)
    }

    /// Wait until a preview is ready or failed. Gives it as it is after `longest`, also when not ready.
    pub fn wait_for_preview(&self, key: &str, longest: Duration) -> Result<Preview, Refused> {
        let until = Instant::now() + longest;
        let mut state = self.shared.lock();
        loop {
            let Some(found) = state.previews.get(key).cloned() else {
                return Err(refused(
                    "no_such_preview",
                    "That preview is not being made. Ask for it again.",
                ));
            };
            let over = !matches!(found.state, PreviewState::Making { .. });
            let left = until.saturating_duration_since(Instant::now());
            if over || left.is_zero() || self.shared.stopping() {
                return Ok(found);
            }
            state = self
                .shared
                .changed
                .wait_timeout(state, left.min(Duration::from_millis(250)))
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }

    /// The video of a ready preview, for the server. The key is checked, since it comes from a web address.
    pub fn preview_file(&self, key: &str) -> Option<PathBuf> {
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let path = self.shared.previews_folder().join(format!("{key}.mp4"));
        // Looked at is used: the cache removes what was used longest ago first.
        path.exists().then(|| {
            touch(&path);
            path
        })
    }
}

impl Shared {
    fn previews_folder(&self) -> PathBuf {
        self.cache.root.join("previews")
    }

    fn start_preview(
        &self,
        timeline: TimelineId,
        slice: Option<SliceId>,
    ) -> Result<Preview, Refused> {
        let then = self.desk.now();
        let t = then.project.timeline(timeline).ok_or_else(|| {
            refused(
                "no_such_timeline",
                format!("There is no edit t{}.", timeline.0),
            )
        })?;
        let layout = lay_out(t);
        let stretch = match slice {
            Some(id) => layout.slice(t, id).ok_or_else(|| {
                refused(
                    "slice_has_no_footage",
                    format!(
                        "Slice s{} has nothing in {} yet, so there is nothing to show.",
                        id.0, t.name
                    ),
                )
            })?,
            None => Stretch {
                from: Frames(0),
                to: layout.length,
            },
        };
        if stretch.to.0 <= stretch.from.0 {
            return Err(refused(
                "empty_edit",
                format!("{} has nothing in it yet.", t.name),
            ));
        }
        let words = captions(&then.project, &then.library, t, &layout);
        let (width, height) = output_size(&then.project, t, ExportSize::Preview, false);
        let key = fingerprint(
            &then.project,
            &then.library,
            t,
            &layout,
            &words,
            stretch,
            (width, height),
        );
        let file = self.previews_folder().join(format!("{key}.mp4"));
        let mut preview = Preview {
            timeline,
            slice,
            stretch,
            key: key.clone(),
            state: PreviewState::Making { percent: 0 },
        };
        let mut state = self.lock();
        if file.exists() {
            touch(&file);
            preview.state = PreviewState::Ready;
            state.previews.insert(key, preview.clone());
            drop(state);
            self.changed.notify_all();
            return Ok(preview);
        }
        // Already on its way: the same answer, not a second copy of the work.
        if let Some(found) = state.previews.get(&key)
            && matches!(found.state, PreviewState::Making { .. })
        {
            let mut found = found.clone();
            (found.timeline, found.slice, found.stretch) = (timeline, slice, stretch);
            return Ok(found);
        }
        std::fs::create_dir_all(self.previews_folder()).map_err(|e| {
            refused(
                "cannot_write",
                format!("Can't make the folder for previews: {e}"),
            )
        })?;
        leftovers::sweep(&self.previews_folder());
        state.next_job += 1;
        let job = JobId(state.next_job);
        state.previews.insert(key.clone(), preview.clone());
        state.preview_queue.push_back(ExportJob {
            id: job,
            timeline,
            order: ExportOrder {
                timelines: vec![timeline],
                name: String::new(),
                folder: self.previews_folder().to_string_lossy().to_string(),
                size: ExportSize::Preview,
                without_missing: true,
                stretch: Some(stretch),
                upscale: false,
            },
            several: false,
            preview: Some(key),
            then: crate::export::then_clone(&then),
        });
        drop(state);
        self.wake.notify_all();
        self.desk.tell(Event::Preview(preview.clone()));
        Ok(preview)
    }

    /// Sets how far the preview that is being made has come. False if the job is no preview.
    pub fn preview_progress(&self, job: JobId, done: f64) -> bool {
        let mut state = self.lock();
        let Some((running, key)) = state.preview_running.clone() else {
            return false;
        };
        if running != job {
            return false;
        }
        let percent = (done * 100.0).clamp(0.0, 99.0) as u8;
        let mut told = None;
        if let Some(p) = state.previews.get_mut(&key)
            && p.state != (PreviewState::Making { percent })
        {
            p.state = PreviewState::Making { percent };
            told = Some(p.clone());
        }
        drop(state);
        if let Some(p) = told {
            self.desk.tell(Event::Preview(p));
        }
        true
    }

    pub fn preview_thread(self: &Arc<Self>) {
        while !self.stopping() {
            let next = {
                let mut state = self.lock();
                let next = state.preview_queue.pop_front();
                if let Some(job) = &next {
                    state.preview_running = job.preview.clone().map(|key| (job.id, key));
                }
                next
            };
            let Some(job) = next else {
                let state = self.lock();
                let _ = self.wake.wait_timeout(state, Duration::from_millis(300));
                continue;
            };
            // Previews are small and quick, so they do not wait for the person's pause.
            let result = self.export_one(&job, Instant::now());
            let key = job.preview.clone().unwrap_or_default();
            let mut state = self.lock();
            state.preview_running = None;
            let mut told = None;
            if let Some(p) = state.previews.get_mut(&key) {
                p.state = match &result {
                    Ok(_) => PreviewState::Ready,
                    Err(problem) => PreviewState::Failed {
                        message: problem.message.chars().take(300).collect(),
                    },
                };
                told = Some(p.clone());
            }
            drop(state);
            self.changed.notify_all();
            if let Some(p) = told {
                self.desk.tell(Event::Preview(p));
            }
        }
    }
}

/// Collects what is hashed as text, so that the debug form of a thing can be hashed without making
/// one big string of it first.
struct HashText(DefaultHasher);

impl std::fmt::Write for HashText {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        s.hash(&mut self.0);
        Ok(())
    }
}

/// A fingerprint of everything that shows or sounds in a stretch of an edit: the pictures of every
/// frame as drawn, the clips and items that sound there, and the files they come from. Places are
/// counted from the start of the stretch.
fn fingerprint(
    project: &Project,
    library: &Library,
    t: &Timeline,
    layout: &editor_core::Layout,
    words: &[editor_core::captions::Caption],
    stretch: Stretch,
    size: (u32, u32),
) -> String {
    let mut h = HashText(DefaultHasher::new());
    let at = stretch.from.0;
    let mut add = |what: &dyn std::fmt::Debug| {
        let _ = write!(h, "{what:?}|");
    };
    add(&(SETTINGS, size, stretch.to.0 - at));
    add(&(
        t.rate,
        t.shape,
        t.fit,
        t.volume,
        t.even_loudness,
        &t.captions,
        &t.lanes,
    ));
    // What is drawn.
    for f in stretch.from.0..stretch.to.0 {
        add(&layers_at_in(project, Some(library), t, layout, words, Frames(f)));
    }
    // What is heard, and the files it comes from.
    let mut files = Vec::new();
    for placed in layout
        .clips
        .iter()
        .filter(|p| p.to.0 > at && p.from.0 < stretch.to.0)
    {
        let mut clip = t.main[placed.index].clone();
        clip.slice = None;
        clip.by_hand.clear();
        add(&(placed.from.0 - at, placed.to.0 - at, &clip));
        if let Some(id) = clip.media() {
            files.push(id);
            if let Some(speech) = library.speech.get(&id) {
                // Music that gives way to talking listens to the talking in this part of the file.
                let from = clip.start;
                let to = from.seconds()
                    + Frames(clip.length.0).seconds(t.rate) * f64::from(clip.speed_percent) / 100.0;
                let said: Vec<_> = speech
                    .words
                    .iter()
                    .filter(|w| w.start >= from && w.start.seconds() <= to)
                    .collect();
                add(&(said, &speech.heard, speech.finished));
            }
        }
        if let Source::Freeze { media, .. } = clip.source {
            files.push(media);
        }
    }
    for placed in layout
        .items
        .iter()
        .filter(|p| p.to.0 > at && p.from.0 < stretch.to.0)
    {
        let mut item = t.items[placed.index].clone();
        item.by_hand.clear();
        item.start = Anchor::Timeline(Frames(0));
        item.end = End::After(Frames(0));
        add(&(placed.from.0 - at, placed.to.0 - at, &item));
        files.extend(item.what.media());
    }
    files.sort();
    files.dedup();
    for id in files {
        if let Some(m) = project.media(id) {
            add(&(id, &m.fingerprint));
        }
    }
    format!("{:016x}", h.0.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::{Clip, ClipId, Media, MediaId, MediaKind, Rate, Ticks};

    fn project() -> Project {
        let mut project = Project::new("t");
        project.media = vec![Arc::new(Media {
            id: MediaId(1),
            name: "m".into(),
            path: String::new(),
            fingerprint: "f".into(),
            kind: MediaKind::Video {
                length: Ticks::from_seconds(100.0),
                rate: Rate {
                    frames: 30,
                    seconds: 1,
                },
                width: 640,
                height: 360,
                has_sound: true,
            },
            word_fixes: Vec::new(),
        })];
        project
    }

    /// Three clips of 90 frames; `first` is the length of the first one.
    fn edit(first: i64) -> Timeline {
        let mut t = Timeline::new(TimelineId(1), "e");
        let clip = |id, at: f64, length| {
            Clip::new(
                ClipId(id),
                Source::Media(MediaId(1)),
                Ticks::from_seconds(at),
                Frames(length),
            )
        };
        t.main = vec![clip(1, 0.0, first), clip(2, 20.0, 90), clip(3, 40.0, 90)];
        t
    }

    /// The key of the middle clip's stretch.
    fn key_of_middle(project: &Project, t: &Timeline) -> String {
        let layout = lay_out(t);
        let middle = layout.clips[1];
        let words = captions(project, &Library::default(), t, &layout);
        fingerprint(
            project,
            &Library::default(),
            t,
            &layout,
            &words,
            Stretch {
                from: middle.from,
                to: middle.to,
            },
            (640, 360),
        )
    }

    #[test]
    fn a_slice_keeps_its_preview_when_other_parts_change_or_it_moves_and_loses_it_when_it_changes()
    {
        let project = project();
        let key = key_of_middle(&project, &edit(90));

        // Another part is louder: this one shows and sounds the same.
        let mut other = edit(90);
        other.main[2].volume = 50;
        assert_eq!(key_of_middle(&project, &other), key);
        // The part before is longer, so this one starts later: still the same video.
        assert_eq!(key_of_middle(&project, &edit(150)), key);
        // Its own sound is changed, or its own picture is.
        let mut quieter = edit(90);
        quieter.main[1].volume = 50;
        assert_ne!(key_of_middle(&project, &quieter), key);
        let mut later = edit(90);
        later.main[1].start = Ticks::from_seconds(21.0);
        assert_ne!(key_of_middle(&project, &later), key);
        // The file it comes from was replaced.
        let mut replaced = project.clone();
        let mut file = (*replaced.media[0]).clone();
        file.fingerprint = "g".into();
        replaced.media[0] = Arc::new(file);
        assert_ne!(key_of_middle(&replaced, &edit(90)), key);
    }
}
