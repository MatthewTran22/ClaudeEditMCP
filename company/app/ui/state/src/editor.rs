//! The one state of the page.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use editor_core::captions::{Caption, captions};
use editor_core::change::play;
use editor_core::review::ReviewRow;
use editor_core::*;
use editor_messages::*;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::connection::{ask, listen};
use crate::files::{DropSpot, drop_files};

/// Small and cheap to copy: every field is only a handle.
#[derive(Clone, Copy)]
pub struct Editor {
    // ---- What the engine told us. Only this file writes these. ----
    pub connected: RwSignal<bool>,
    pub project: RwSignal<Arc<Project>>,
    /// Put it in `address::sound`, so that old sound is never played.
    pub version: RwSignal<u64>,
    pub folder: RwSignal<String>,
    /// Words (without loudness) and facts of every file.
    pub library: RwSignal<Arc<Library>>,
    pub history: RwSignal<History>,
    pub media: RwSignal<HashMap<MediaId, MediaStatus>>,
    pub jobs: RwSignal<Vec<Job>>,
    pub saved: RwSignal<SaveState>,
    /// None: built without Claude. Then the slot and the Changes tab stay away.
    pub assistant: RwSignal<Option<AssistantStatus>>,
    /// What Claude changed since "Keep all".
    pub review: RwSignal<Vec<ReviewRow>>,
    /// What is marked yellow, worked out from `review`.
    pub marks: Memo<Marks>,

    // ---- What is on screen ----
    pub open_timeline: RwSignal<TimelineId>,
    /// A changed copy of the open timeline, while the person drags. Everything draws it instead of the
    /// real one. See `edit_dragged`.
    pub dragged: RwSignal<Option<Arc<Timeline>>>,
    /// Looking at the edit as it was before Claude. Nothing can be changed meanwhile.
    pub before: RwSignal<Option<Arc<Project>>>,
    /// The timeline to draw: the dragged copy, the one before Claude, or the real one.
    pub timeline: Memo<Arc<Timeline>>,
    pub layout: Memo<Arc<Layout>>,
    pub captions: Memo<Arc<Vec<Caption>>>,

    // ---- What the person is doing ----
    /// The frame on screen. The player moves it while playing; everyone else uses `seek`.
    pub playhead: RwSignal<Frames>,
    /// Goes up with every jump, so that the player can tell a jump from its own progress.
    pub jumps: RwSignal<u64>,
    pub playing: RwSignal<bool>,
    /// 1 is normal, 2 is twice as fast, below zero is backwards.
    pub play_speed: RwSignal<f64>,
    /// Stop here, for "Play" on a row in Changes.
    pub play_until: RwSignal<Option<Frames>>,
    /// Show this frame instead of the playhead, while an edge is dragged.
    pub peek: RwSignal<Option<Frames>>,
    /// How loud the preview is, 0 to 100. Not saved, not exported.
    pub listening_volume: RwSignal<u8>,
    pub selection: RwSignal<Selection>,
    pub view: RwSignal<View>,
    pub snap: RwSignal<bool>,
    pub source: RwSignal<Option<SourceView>>,
    pub right_tab: RwSignal<Tab>,
    /// The line in the middle of the tools row, and whether it offers Undo.
    pub notice: RwSignal<Option<(String, bool)>>,
    /// Things that went wrong, each kept until the person closes it: a message that fades can be missed.
    pub problems: RwSignal<Vec<String>>,
    pub files_over: RwSignal<Option<DropSpot>>,
    /// Where those files would land. Written by the part they are above.
    pub landing: RwSignal<Option<ImportTo>>,
    /// This is the app, with a real window. Files and the clipboard then come through the engine. In a
    /// browser the page does it itself with `files::install`.
    pub has_window: RwSignal<bool>,
    // ---- Watching. Only this file writes `previews` and `put_in_front`. ----
    /// Every preview the engine told us about, by its key. A key names exactly what shows in it, so a
    /// preview of an older state of a slice can never be taken for the new one.
    pub previews: RwSignal<HashMap<String, Preview>>,
    /// Claude asked to put this slice (None: the whole video) in front of the person. The number goes up
    /// with each ask, so asking for the same slice twice still shows it again.
    pub put_in_front: RwSignal<Option<(Option<SliceId>, u64)>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    pub clips: Vec<ClipId>,
    pub items: Vec<ItemId>,
    /// Cut pieces: a chosen cut mark.
    pub cuts: Vec<ClipId>,
    /// A chosen caption: its clip and its first and last word.
    pub caption: Option<(ClipId, WordKey, WordKey)>,
    /// A stretch marked on the ruler.
    pub stretch: Option<(Frames, Frames)>,
    /// The overlay or text has the arrow keys, because it was clicked in the preview.
    pub in_preview: bool,
}

/// Which part of the timeline is in view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// The frame at the left edge. Not whole, so that scrolling is smooth.
    pub from: f64,
    pub pixels_per_frame: f64,
    /// Pixels for footage, without the lane names.
    pub width: f64,
}

/// A raw file in the preview.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourceView {
    pub media: MediaId,
    pub at: Ticks,
    pub from: Option<Ticks>,
    pub to: Option<Ticks>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Details,
    Changes,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    /// Changed clips, and cut pieces that Claude cut.
    pub clips: HashSet<ClipId>,
    pub items: HashSet<ItemId>,
    /// How many changes each timeline has.
    pub counts: HashMap<TimelineId, usize>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        *self
            == Selection {
                in_preview: self.in_preview,
                ..Selection::default()
            }
    }
}

impl View {
    pub fn x(&self, frame: Frames) -> f64 {
        (frame.0 as f64 - self.from) * self.pixels_per_frame
    }

    pub fn frame(&self, x: f64) -> Frames {
        Frames((self.from + x / self.pixels_per_frame).round() as i64)
    }
}

/// The state, from anywhere inside the page.
pub fn editor() -> Editor {
    expect_context::<Editor>()
}

/// Called once, by the shell.
pub fn start() -> Editor {
    let editor = Editor::new();
    provide_context(editor);
    listen(editor);
    crate::files::install(editor);
    editor
}

impl Editor {
    fn new() -> Editor {
        let project = RwSignal::new(Arc::new(Project::new("")));
        let library = RwSignal::new(Arc::new(Library::default()));
        let open_timeline = RwSignal::new(TimelineId(1));
        let dragged = RwSignal::new(None::<Arc<Timeline>>);
        let before = RwSignal::new(None::<Arc<Project>>);
        let review = RwSignal::new(Vec::<ReviewRow>::new());

        let timeline = Memo::new(move |_| {
            let project = before.get().unwrap_or_else(|| project.get());
            let open = dragged
                .get()
                .or_else(|| project.timeline(open_timeline.get()).cloned());
            // The open timeline may just have been undone.
            open.or_else(|| project.timelines.first().cloned())
                .unwrap_or_else(|| Arc::new(Timeline::new(TimelineId(0), "")))
        });
        let layout = Memo::new(move |_| Arc::new(lay_out(&timeline.get())));
        let captions = Memo::new(move |_| {
            Arc::new(captions(
                &project.get(),
                &library.get(),
                &timeline.get(),
                &layout.get(),
            ))
        });
        let marks = Memo::new(move |_| marks_from(&review.read()));

        Editor {
            connected: RwSignal::new(false),
            project,
            version: RwSignal::new(0),
            folder: RwSignal::new(String::new()),
            library,
            history: RwSignal::default(),
            media: RwSignal::default(),
            jobs: RwSignal::default(),
            saved: RwSignal::new(SaveState::Saved),
            assistant: RwSignal::new(None),
            review,
            marks,
            open_timeline,
            dragged,
            before,
            timeline,
            layout,
            captions,
            playhead: RwSignal::default(),
            jumps: RwSignal::new(0),
            playing: RwSignal::new(false),
            play_speed: RwSignal::new(1.0),
            play_until: RwSignal::new(None),
            peek: RwSignal::new(None),
            listening_volume: RwSignal::new(80),
            selection: RwSignal::default(),
            view: RwSignal::new(View {
                from: 0.0,
                pixels_per_frame: 0.5,
                width: 1344.0,
            }),
            snap: RwSignal::new(true),
            source: RwSignal::new(None),
            right_tab: RwSignal::new(Tab::Details),
            notice: RwSignal::new(None),
            problems: RwSignal::new(Vec::new()),
            files_over: RwSignal::new(None),
            landing: RwSignal::new(None),
            has_window: RwSignal::new(false),
            previews: RwSignal::default(),
            put_in_front: RwSignal::new(None),
        }
    }

    // ---- Doing things ----

    /// Change the project, as one step. A refusal is shown to the person.
    pub fn edit(self, title: &str, commands: Vec<Command>) {
        self.send(Request::Edit {
            title: title.into(),
            commands,
        });
    }

    /// Show the result of these commands without doing them, while the person drags. Always starts from
    /// the real timeline, so call it with the whole change each time. Clears nothing if they are refused.
    pub fn preview_drag(self, commands: &[Command]) -> Result<(), Refused> {
        let mut draft = self.project.read_untracked().as_ref().clone();
        let library = self.library.get_untracked();
        for command in commands {
            apply(&mut draft, &library, apply::By::PERSON, command)?;
        }
        self.dragged
            .set(draft.timeline(self.open_timeline.get_untracked()).cloned());
        Ok(())
    }

    /// Let go of a drag: do it for real. The dragged copy stays on screen until the engine answers, so
    /// nothing jumps back for a moment. No commands means the drag was cancelled.
    pub fn finish_drag(self, title: &str, commands: Vec<Command>) {
        let title = title.to_string();
        spawn_local(async move {
            if !commands.is_empty() {
                self.ask_or_tell(Request::Edit { title, commands }).await;
            }
            self.dragged.set(None);
            self.peek.set(None);
            let _ = ask(Request::Dragging { now: false }).await;
        });
    }

    /// Claude's changes wait while the person drags.
    pub fn begin_drag(self) {
        self.send(Request::Dragging { now: true });
    }

    /// Ask for something whose answer does not matter. A refusal is shown to the person.
    pub fn send(self, request: Request) {
        spawn_local(async move {
            self.ask_or_tell(request).await;
        });
    }

    /// Ask, and show a refusal to the person. None when it was refused.
    pub async fn ask_or_tell(self, request: Request) -> Option<Reply> {
        match ask(request).await {
            Ok(reply) => Some(reply),
            Err(problem) => {
                self.report(&problem.message);
                None
            }
        }
    }

    /// Say what went wrong, and keep saying it until the person closes it.
    pub fn report(self, text: &str) {
        self.problems.update(|all| {
            if !all.iter().any(|t| t == text) {
                all.push(text.to_string());
            }
        });
    }

    /// Say something in the middle of the tools row for 6 seconds.
    pub fn tell(self, text: &str, can_undo: bool) {
        let said = Some((text.to_string(), can_undo));
        self.notice.set(said.clone());
        spawn_local(async move {
            gloo_timers::future::TimeoutFuture::new(6000).await;
            if self.notice.get_untracked() == said {
                self.notice.set(None);
            }
        });
    }

    /// Move the playhead by hand.
    pub fn seek(self, to: Frames) {
        let last = self.layout.read_untracked().length;
        self.playhead.set(Frames(to.0.clamp(0, last.0.max(0))));
        self.jumps.update(|n| *n += 1);
    }

    pub fn choose(self, selection: Selection) {
        self.selection.set(selection);
        self.right_tab.set(Tab::Details);
    }

    // ---- Following the engine ----

    pub(crate) async fn load_everything(self) {
        let Ok(Reply::Everything(all)) = ask(Request::Everything).await else {
            return;
        };
        let all = *all;
        self.library.update(|l| {
            *l = Arc::new(Library {
                facts: all.facts,
                ..Library::default()
            })
        });
        self.version.set(all.version);
        if all
            .project
            .timeline(self.open_timeline.get_untracked())
            .is_none()
            && let Some(first) = all.project.timelines.first()
        {
            self.open_timeline.set(first.id);
        }
        self.project.set(all.project.clone());
        self.folder.set(all.folder);
        self.history.set(all.history);
        self.media
            .set(all.media.into_iter().map(|m| (m.id, m)).collect());
        self.jobs.set(all.jobs);
        self.saved.set(all.saved);
        self.assistant.set(all.assistant);
        self.has_window.set(all.has_window);
        if !self.connected.get_untracked() {
            self.connected.set(true);
            self.send(Request::Log {
                level: "info".into(),
                text: format!("page ready, version {}", all.version),
            });
        }
        if let Some(text) = all.reopened {
            self.tell(&text, false);
        }
        self.load_review();
        for media in all.project.media.iter().filter(|m| m.kind.has_sound()) {
            self.load_speech(media.id).await;
        }
    }

    async fn load_speech(self, media: MediaId) {
        if let Ok(Reply::Speech(speech)) = ask(Request::Speech { media }).await {
            self.library.update(|l| {
                Arc::make_mut(l).speech.insert(media, Arc::from(speech));
            });
        }
    }

    fn load_review(self) {
        if self.assistant.read_untracked().is_none() {
            return;
        }
        spawn_local(async move {
            if let Ok(Reply::Review(rows)) = ask(Request::Review).await {
                self.review.set(rows);
            }
        });
    }

    pub(crate) fn lost_engine(self) {
        self.connected.set(false);
        self.playing.set(false);
    }

    pub(crate) async fn take_event(self, event: Event) {
        match event {
            Event::Changed {
                version,
                by,
                changes,
                next_id,
                history,
                notes,
                ..
            } => {
                if version <= self.version.get_untracked() {
                    return; // already in what we loaded
                }
                if version != self.version.get_untracked() + 1 {
                    return self.load_everything().await;
                }
                self.change_project(&changes, next_id);
                self.version.set(version);
                self.history.set(history);
                self.load_review();
                for note in notes.iter().filter(|_| by == Author::Person) {
                    self.report(note);
                }
            }
            Event::Reopened => self.load_everything().await,
            Event::Heard { media, part } => self.library.update(|l| {
                let speech = Arc::make_mut(l).speech.entry(media).or_default();
                Arc::make_mut(speech).put(&part);
            }),
            Event::Facts { media, facts } => self.library.update(|l| {
                Arc::make_mut(l).facts.insert(media, facts);
            }),
            Event::Media(status) => self.media.update(|all| {
                all.insert(status.id, status);
            }),
            Event::Jobs(jobs) => self.jobs.set(jobs),
            Event::Saved(state) => self.saved.set(state),
            Event::Assistant(status) => self.assistant.set(Some(status)),
            Event::FilesOver { x, y, names } => self.files_over.set(Some(DropSpot { x, y, names })),
            Event::FilesLeft => {
                self.files_over.set(None);
                self.landing.set(None);
            }
            Event::FilesDropped { x, y, paths } => drop_files(self, x, y, paths).await,
            Event::Notice { text, can_undo } => self.tell(&text, can_undo),
            Event::Show { timeline } => self.open_timeline.set(timeline),
            Event::Watch { timeline, slice } => {
                self.open_timeline.set(timeline);
                let round = self.put_in_front.get_untracked().map_or(1, |(_, n)| n + 1);
                self.put_in_front.set(Some((slice, round)));
            }
            Event::Preview(preview) => self.previews.update(|all| {
                all.insert(preview.key.clone(), preview);
            }),
        }
    }

    /// Play the changes, and keep the playhead on the footage it was on.
    fn change_project(self, changes: &[Change], next_id: u32) {
        let open = self.open_timeline.get_untracked();
        let under = {
            let project = self.project.read_untracked();
            project
                .timeline(open)
                .and_then(|t| lay_out(t).footage_at(t, self.playhead.get_untracked()))
        };
        let mut project = self.project.get_untracked().as_ref().clone();
        play(&mut project, changes);
        project.next_id = next_id;
        let was = self.playhead.get_untracked();
        let now = project.timeline(open).map_or(Frames::ZERO, |t| {
            let layout = lay_out(t);
            let moved = under.and_then(|(clip, at)| layout.frame_of(t, clip, at));
            Frames(moved.unwrap_or(was).0.clamp(0, layout.length.0))
        });
        if project.timeline(open).is_none()
            && let Some(first) = project.timelines.first()
        {
            self.open_timeline.set(first.id);
        }
        self.project.set(Arc::new(project));
        if now != was {
            self.seek(now);
        }
        let t = self.timeline.get_untracked();
        self.selection.update(|s| {
            s.clips.retain(|id| t.clip(*id).is_some_and(Clip::is_live));
            s.cuts
                .retain(|id| t.clip(*id).is_some_and(|c| !c.is_live()));
            s.items.retain(|id| t.item(*id).is_some());
            s.caption = s
                .caption
                .filter(|(id, ..)| t.clip(*id).is_some_and(Clip::is_live));
        });
    }
}

fn marks_from(rows: &[ReviewRow]) -> Marks {
    let mut marks = Marks::default();
    for row in rows.iter().filter(|r| !r.undone) {
        marks.clips.extend(row.clip);
        marks.items.extend(row.item);
        *marks.counts.entry(row.timeline).or_default() += 1;
    }
    marks
}

impl Editor {
    /// Keep a small setting, such as the size of a panel. It is kept by the engine, beside the projects:
    /// in the app the page's own address changes at every start, so the browser would forget it.
    pub fn remember(self, name: &str, value: &str) {
        // Only a convenience, so a refusal is not shown.
        let (name, value) = (name.to_string(), value.to_string());
        spawn_local(async move {
            let _ = ask(Request::Remember { name, value }).await;
        });
    }
}

/// What `Editor::remember` kept, if anything.
pub async fn recall(name: &str) -> Option<String> {
    match ask(Request::Recall {
        name: name.to_string(),
    })
    .await
    {
        Ok(Reply::Remembered(value)) => value,
        _ => None,
    }
}
