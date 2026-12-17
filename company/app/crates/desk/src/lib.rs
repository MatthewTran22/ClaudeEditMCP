//! The open project. One lock guards it, every change goes through it, and it tells everyone what changed.
//!
//! The lock is only ever held for work in memory, well under a millisecond. Never read a file, wait for
//! a program or run a script while holding it.

mod files;
mod save;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use editor_core::apply::By;
use editor_core::change::{Author, Change, Step, compare, play, reversed};
use editor_core::review::{REDO_ONE, ReviewRow, RowId, UNDO_ONE, rows};
use editor_core::{
    Command, Facts, HeardPart, Library, LibrarySound, Made, MediaId, Project, Refused, SliceChange,
    SliceState, Span, Speech, Timeline, apply, refused,
};
use editor_messages::{Event, History, HistoryStep, SaveState};
use tokio::sync::broadcast;

use files::{LogLine, RUNNING, Saved};
use save::Saver;

pub type Events = broadcast::Sender<Event>;

pub struct Desk {
    folder: PathBuf,
    open: Mutex<Open>,
    /// Signalled when the person lets go of a drag.
    hand: Condvar,
    events: Events,
    saver: Saver,
    /// What the last ending of the app lost, if it ended badly. For the page to say once.
    reopened: Option<String>,
    /// Held for as long as the project is open, so a second copy of the app cannot open it too.
    _folder_lock: std::fs::File,
}

/// Bin entries older than this may go for good. The person decides before that, and only they can.
const BIN_DAYS: u64 = 30;

/// A drag older than this is taken as over (the page may have crashed before saying so).
pub const DRAG_EXPIRES: Duration = Duration::from_secs(10);

fn still_dragging(open: &Open, now: Instant) -> bool {
    match open.dragging_since {
        Some(since) => now.saturating_duration_since(since) < DRAG_EXPIRES,
        None => false,
    }
}

struct Open {
    project: Arc<Project>,
    library: Library,
    /// Oldest first. Those after `now` were undone.
    steps: Vec<Step>,
    now: u64,
    kept: u64,
    last_number: u64,
    version: u64,
    /// When the person started dragging. Expires, because a page that dies mid-drag never says it stopped.
    dragging_since: Option<Instant>,
}

/// The project at one moment, to read or to try edits on without holding the lock.
#[derive(Clone)]
pub struct Draft {
    pub project: Project,
    pub library: Library,
    /// What it was taken from. `Desk::commit` refuses if the project moved on since.
    pub version: u64,
    original: Arc<Project>,
}

/// What a finished edit gives back.
#[derive(Clone, Debug)]
pub struct Done {
    pub step: u64,
    pub version: u64,
    pub made: Made,
}

/// The project at one moment, for reading.
pub struct Now {
    pub project: Arc<Project>,
    pub library: Library,
    pub version: u64,
    pub step: u64,
}

impl Desk {
    /// Open a project folder, or start a new project if it has none.
    pub fn open(folder: &Path, name: &str, events: Events) -> Result<Desk, Refused> {
        std::fs::create_dir_all(folder).map_err(|e| {
            refused(
                "cannot_open",
                format!("Can't use {}: {e}", folder.display()),
            )
        })?;
        let folder_lock = files::lock(folder)?;
        let opened = files::read(folder, name)?;
        let saver = Saver::start(folder, opened.last_line, events.clone())?;
        let compact = opened.compact;
        let reopened = opened.bad_ending.as_ref().map(|bad| {
            let at = opened.steps.iter().rev().find(|s| s.number == opened.now).map_or("the start".to_string(), |s| format!("\"{}\"", s.title));
            if bad.half_step {
                format!("The editor did not close properly last time. The last change was still being saved and is lost. The project is as it was after {at}.")
            } else {
                "The editor did not close properly last time. Nothing is known to be lost.".to_string()
            }
        });
        // Not being able to write this only means a later bad ending goes unnoticed.
        let _ = std::fs::write(folder.join(RUNNING), std::process::id().to_string());
        let open = Open {
            project: Arc::new(opened.project),
            library: opened.library,
            last_number: opened
                .steps
                .iter()
                .map(|s| s.number)
                .max()
                .unwrap_or(0)
                .max(opened.now),
            steps: opened.steps,
            now: opened.now,
            kept: opened.kept,
            version: 1,
            dragging_since: None,
        };
        let desk = Desk {
            folder: folder.to_path_buf(),
            open: Mutex::new(open),
            hand: Condvar::new(),
            events,
            saver,
            reopened,
            _folder_lock: folder_lock,
        };
        desk.clear_old_bin();
        if compact {
            desk.save_whole();
        }
        Ok(desk)
    }

    fn lock(&self) -> MutexGuard<'_, Open> {
        // Edits are made on a copy and swapped in, so the project is whole even if a thread died here.
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Says what was lost when the editor was not closed properly last time. None after a good ending.
    pub fn reopened(&self) -> Option<String> {
        self.reopened.clone()
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Cheap: nothing is copied but a few pointers.
    pub fn now(&self) -> Now {
        let open = self.lock();
        Now {
            project: open.project.clone(),
            library: open.library.clone(),
            version: open.version,
            step: open.now,
        }
    }

    pub fn tell(&self, event: Event) {
        // Fails only when no page is listening, which is fine.
        let _ = self.events.send(event);
    }

    // ---- Editing ----

    /// What the person does by hand: one step, all of it or nothing.
    pub fn edit(&self, title: &str, commands: &[Command]) -> Result<Done, Refused> {
        self.edit_with(title, |draft| {
            let mut made = Made::default();
            let by = By {
                time: seconds_now(),
                ..By::PERSON
            };
            for command in commands {
                add(
                    &mut made,
                    apply(&mut draft.project, &draft.library, by, command)?,
                );
            }
            Ok(made)
        })
    }

    /// The same, for edits whose later commands need names made by earlier ones, such as adding a file
    /// and putting it on Main. `change` runs under the lock, so it must be quick.
    pub fn edit_with(
        &self,
        title: &str,
        change: impl FnOnce(&mut Draft) -> Result<Made, Refused>,
    ) -> Result<Done, Refused> {
        let mut open = self.lock();
        let mut draft = open.draft();
        let made = change(&mut draft)?;
        Ok(self.finish(&mut open, draft, Author::Person, title, made))
    }

    pub fn draft(&self) -> Draft {
        self.lock().draft()
    }

    /// Make a draft the real project, as one step by Claude. Refused with `moved_on` when something
    /// changed since the draft was taken: run the script again on a new draft.
    pub fn commit(&self, draft: Draft, title: &str, made: Made) -> Result<Done, Refused> {
        if let SaveState::Failed { message } = self.saver.state() {
            return Err(refused(
                "not_saved",
                format!("The project cannot be saved, so nothing was changed. {message}"),
            ));
        }
        let mut open = self.lock();
        if open.version != draft.version || still_dragging(&open, Instant::now()) {
            return Err(refused(
                "moved_on",
                "The person changed something meanwhile.",
            ));
        }
        Ok(self.finish(&mut open, draft, Author::Claude, title, made))
    }

    fn finish(&self, open: &mut Open, draft: Draft, by: Author, title: &str, made: Made) -> Done {
        let changes = compare(&draft.original, &draft.project);
        if changes.is_empty() {
            return Done {
                step: open.now,
                version: open.version,
                made,
            };
        }
        open.last_number += 1;
        let step = Step {
            number: open.last_number,
            on_top_of: open.now,
            by,
            title: title.into(),
            time: seconds_now(),
            changes,
            next_id: draft.project.next_id,
        };
        let now = open.now;
        open.steps.retain(|s| s.number <= now);
        open.steps.push(step.clone());
        open.now = step.number;
        open.project = Arc::new(draft.project);
        let changes = step.changes.clone();
        self.saver.line(LogLine::Step(Box::new(step)));
        if open.steps.len().is_multiple_of(200) {
            self.saver.whole(open.to_save());
        }
        self.announce(open, by, title, changes, made.notes.clone());
        Done {
            step: open.now,
            version: open.version,
            made,
        }
    }

    fn announce(
        &self,
        open: &mut Open,
        by: Author,
        title: &str,
        changes: Vec<Change>,
        notes: Vec<String>,
    ) {
        open.version += 1;
        let next_id = open.project.next_id;
        self.tell(Event::Changed {
            version: open.version,
            by,
            title: title.into(),
            changes,
            next_id,
            history: open.history(),
            notes,
        });
    }

    // ---- History ----

    pub fn undo(&self) -> Result<(), Refused> {
        let mut open = self.lock();
        let to = open
            .steps
            .iter()
            .rev()
            .find(|s| s.number <= open.now)
            .map(|s| s.on_top_of);
        let to = to.ok_or_else(|| refused("nothing_to_undo", "Nothing to undo."))?;
        self.go(&mut open, to);
        Ok(())
    }

    pub fn redo(&self) -> Result<(), Refused> {
        let mut open = self.lock();
        let to = open
            .steps
            .iter()
            .find(|s| s.number > open.now)
            .map(|s| s.number);
        let to = to.ok_or_else(|| refused("nothing_to_redo", "Nothing to redo."))?;
        self.go(&mut open, to);
        Ok(())
    }

    pub fn go_to(&self, step: u64) -> Result<(), Refused> {
        let mut open = self.lock();
        let oldest = open.steps.first().map_or(open.now, |s| s.on_top_of);
        if step != oldest && !open.steps.iter().any(|s| s.number == step) {
            return Err(refused("no_such_step", "That step is no longer there."));
        }
        self.go(&mut open, step);
        Ok(())
    }

    fn go(&self, open: &mut Open, to: u64) {
        let changes = changes_between(&open.steps, open.now, to);
        let mut project = open.project.as_ref().clone();
        play(&mut project, &changes);
        open.project = Arc::new(project);
        let title = if to < open.now { "Undo" } else { "Redo" };
        open.now = to;
        self.saver.line(LogLine::NowAt(to));
        self.announce(open, Author::Person, title, changes, Vec::new());
    }

    pub fn history(&self) -> History {
        self.lock().history()
    }

    /// The step that was in force just before this moment (seconds since 1970). To remember where things
    /// stood when Claude connected, and put everything back there later.
    pub fn step_before(&self, time: u64) -> u64 {
        let open = self.lock();
        let first = open.steps.first().map_or(open.now, |s| s.on_top_of);
        open.steps
            .iter()
            .rev()
            .find(|s| s.number <= open.now && s.time < time)
            .map_or(first, |s| s.number)
    }

    /// How many steps by Claude and by the person came after a step, among those in force.
    pub fn steps_since(&self, step: u64) -> (usize, usize) {
        let open = self.lock();
        let after = open
            .steps
            .iter()
            .filter(|s| s.number > step && s.number <= open.now);
        let claude = after.clone().filter(|s| s.by == Author::Claude).count();
        (claude, after.count() - claude)
    }

    /// Puts everything back as it was after `step`, in one go: "before this Claude connected". It can be
    /// redone. The person's own changes after that step go too, so they are only taken with `even_mine`.
    pub fn put_back_to(&self, step: u64, even_mine: bool) -> Result<(), Refused> {
        let mut open = self.lock();
        let oldest = open.steps.first().map_or(open.now, |s| s.on_top_of);
        if step != oldest && !open.steps.iter().any(|s| s.number == step) {
            return Err(refused("no_such_step", "That step is no longer there."));
        }
        if step >= open.now {
            return Err(refused(
                "nothing_to_undo",
                "Nothing has changed since then.",
            ));
        }
        let mine = open
            .steps
            .iter()
            .filter(|s| s.number > step && s.number <= open.now && s.by == Author::Person)
            .count();
        if mine > 0 && !even_mine {
            let changes = if mine == 1 {
                "1 change".to_string()
            } else {
                format!("{mine} changes")
            };
            return Err(refused(
                "has_your_changes",
                format!("This also takes back {changes} you made."),
            ));
        }
        self.go(&mut open, step);
        Ok(())
    }

    // ---- Claude's changes ----

    /// The steps in force since "Keep all", and the project, for `review::rows`.
    pub fn review(&self) -> Vec<ReviewRow> {
        let open = self.lock();
        let (project, library, steps) = (
            open.project.clone(),
            open.library.clone(),
            open.unkept_steps(),
        );
        drop(open);
        rows(&project, &library, &steps)
    }

    pub fn keep_all(&self) {
        let mut open = self.lock();
        open.kept = open.now;
        self.saver.line(LogLine::KeptUpTo(open.kept));
        self.announce(
            &mut open,
            Author::Person,
            "Keep all",
            Vec::new(),
            Vec::new(),
        );
    }

    /// The project before Claude's first change since "Keep all", and how many steps of the person's own
    /// came after it. None when Claude changed nothing.
    fn before_claude(open: &Open) -> Option<(u64, usize)> {
        let steps = open.unkept_steps();
        let first = steps.iter().position(|s| s.by == Author::Claude)?;
        let mine = steps[first..]
            .iter()
            .filter(|s| s.by == Author::Person)
            .count();
        Some((steps[first].on_top_of, mine))
    }

    pub fn project_before_claude(&self) -> Arc<Project> {
        let open = self.lock();
        let Some((step, _)) = Self::before_claude(&open) else {
            return open.project.clone();
        };
        let mut project = open.project.as_ref().clone();
        play(&mut project, &changes_between(&open.steps, open.now, step));
        Arc::new(project)
    }

    pub fn undo_all_by_claude(&self, even_mine: bool) -> Result<(), Refused> {
        let mut open = self.lock();
        let (step, mine) = Self::before_claude(&open)
            .ok_or_else(|| refused("nothing_to_undo", "Claude changed nothing."))?;
        if mine > 0 && !even_mine {
            let changes = if mine == 1 {
                "1 change".to_string()
            } else {
                format!("{mine} changes")
            };
            return Err(refused(
                "has_your_changes",
                format!("This also takes back {changes} you made."),
            ));
        }
        self.go(&mut open, step);
        Ok(())
    }

    /// Take back one row of Review as a step of its own.
    pub fn undo_change(&self, row: RowId) -> Result<Done, Refused> {
        let change = self.change(row)?;
        match &change {
            // A cut, or a clip that was added: it is switched off, so that it can come back in its place.
            Change::Clip {
                after: Some(after),
                before,
                ..
            } if after.cut.is_some() && before.as_ref().is_none_or(|b| b.cut.is_none()) => self
                .edit(
                    UNDO_ONE,
                    &[Command::BringBack {
                        clips: vec![after.id],
                    }],
                ),
            Change::Clip {
                before: None,
                after: Some(after),
                ..
            } => self.edit(
                UNDO_ONE,
                &[Command::Delete {
                    clips: vec![after.id],
                    leave_gap: false,
                    why: "taken back".into(),
                }],
            ),
            Change::Timeline {
                before: None,
                after: Some(_),
                ..
            } if self.now().project.timelines.len() < 2 => Err(refused(
                "last_edit",
                "This is the only edit. Make another first.",
            )),
            Change::Timeline {
                before: Some(before),
                after: Some(after),
            } if before.slices != after.slices => {
                self.play_slices(change.clone(), after, before, UNDO_ONE)
            }
            _ => self.play_one(change.reversed(), UNDO_ONE),
        }
    }

    pub fn redo_change(&self, row: RowId) -> Result<Done, Refused> {
        let change = self.change(row)?;
        match &change {
            Change::Clip {
                timeline,
                after: Some(after),
                before,
            } if after.cut.is_some() && before.as_ref().is_none_or(|b| b.cut.is_none()) => {
                let note = after
                    .cut
                    .as_ref()
                    .map(|n| n.why.clone())
                    .unwrap_or_default();
                // The piece may have been glued to its neighbours, so look for the clip that has its footage now.
                let project = self.now().project;
                let t = project.timeline(*timeline).ok_or_else(changed_since)?;
                let span = Span {
                    from: after.start,
                    to: after.end(t.rate),
                };
                let holds = |c: &&editor_core::Clip| {
                    c.is_live()
                        && c.source == after.source
                        && c.start <= span.from
                        && c.end(t.rate) >= span.to
                };
                let clip = t
                    .clip(after.id)
                    .filter(holds)
                    .or_else(|| t.main.iter().find(holds))
                    .ok_or_else(changed_since)?;
                self.edit(
                    REDO_ONE,
                    &[Command::Cut {
                        clip: clip.id,
                        spans: vec![span],
                        why: note,
                    }],
                )
            }
            Change::Clip {
                before: None,
                after: Some(after),
                ..
            } => self.edit(
                REDO_ONE,
                &[Command::BringBack {
                    clips: vec![after.id],
                }],
            ),
            Change::Timeline {
                before: None,
                after: Some(made),
            } => {
                // Taking a new edit back removed all of it, so what was in it comes back too.
                let mut all = vec![change.clone()];
                all.extend(
                    self.step_changes(row.step)?
                        .into_iter()
                        .filter(|c| in_timeline(c, made.id)),
                );
                self.play_all(all, REDO_ONE)
            }
            Change::Timeline {
                before: Some(before),
                after: Some(after),
            } if before.slices != after.slices => {
                self.play_slices(change.clone(), before, after, REDO_ONE)
            }
            _ => self.play_one(change, REDO_ONE),
        }
    }

    /// Takes a change of slices back, or does it again. A slice that was dropped or kept again has clips
    /// that were switched off or on with it, so those go through the command, which handles them.
    fn play_slices(
        &self,
        change: Change,
        from: &Timeline,
        to: &Timeline,
        title: &str,
    ) -> Result<Done, Refused> {
        let forward = title == REDO_ONE;
        let change = if forward { change } else { change.reversed() };
        self.edit_with(title, |draft| {
            let t = draft
                .project
                .timeline(to.id)
                .ok_or_else(changed_since)?
                .clone();
            let mut made = Made::default();
            for slice in &to.slices {
                let was = from.slice(slice.id).map(|s| s.state);
                let state = t.slice(slice.id).map(|s| s.state);
                let crosses = |a: Option<SliceState>, b: SliceState| {
                    (a == Some(SliceState::Dropped)) != (b == SliceState::Dropped)
                };
                if was.is_some_and(|w| crosses(Some(w), slice.state)) && state != Some(slice.state)
                {
                    add(
                        &mut made,
                        apply(
                            &mut draft.project,
                            &draft.library,
                            By {
                                time: seconds_now(),
                                ..By::PERSON
                            },
                            &Command::ChangeSlice {
                                slice: slice.id,
                                to: SliceChange {
                                    state: Some(slice.state),
                                    ..Default::default()
                                },
                            },
                        )?,
                    );
                }
            }
            // Only the slices this row is about change: the others may have moved on since.
            let now = draft.project.timeline(to.id).ok_or_else(changed_since)?;
            let slices = merge_slices(now, from, to)?;
            let change = match change {
                Change::Timeline {
                    before,
                    after: Some(after),
                } => {
                    let mut after = *after;
                    after.slices = slices;
                    Change::Timeline {
                        before,
                        after: Some(Box::new(after)),
                    }
                }
                other => other,
            };
            play(&mut draft.project, &[change]);
            Ok(made)
        })
    }

    fn step_changes(&self, step: u64) -> Result<Vec<Change>, Refused> {
        let open = self.lock();
        let found = open.steps.iter().find(|s| s.number == step);
        found
            .map(|s| s.changes.clone())
            .ok_or_else(|| refused("no_such_change", "That change is no longer there."))
    }

    fn change(&self, row: RowId) -> Result<Change, Refused> {
        let open = self.lock();
        let step = open.steps.iter().find(|s| s.number == row.step);
        step.and_then(|s| s.changes.get(row.change))
            .cloned()
            .ok_or_else(|| refused("no_such_change", "That change is no longer there."))
    }

    /// Only when the thing still looks as it did right after the change.
    fn play_one(&self, change: Change, title: &str) -> Result<Done, Refused> {
        let mut open = self.lock();
        let mut draft = open.draft();
        let fits = match &change {
            Change::Item {
                timeline, before, ..
            } => {
                let t = draft
                    .project
                    .timeline(*timeline)
                    .ok_or_else(changed_since)?;
                let id = before.as_ref().map(|i| i.id);
                id.is_none_or(|id| t.item(id) == before.as_deref())
            }
            Change::Clip {
                timeline, before, ..
            } => {
                let t = draft
                    .project
                    .timeline(*timeline)
                    .ok_or_else(changed_since)?;
                let id = before.as_ref().map(|c| c.id);
                id.is_none_or(|id| t.clip(id) == before.as_deref())
            }
            Change::ClipOrder {
                timeline, before, ..
            } => {
                let t = draft
                    .project
                    .timeline(*timeline)
                    .ok_or_else(changed_since)?;
                t.main.iter().map(|c| c.id).eq(before.iter().copied())
            }
            Change::Timeline {
                before: Some(before),
                ..
            } => draft.project.timeline(before.id).is_some(),
            // Only while the name is still the one the change gave it.
            Change::ProjectName { before, .. } => draft.project.name == *before,
            Change::Media { before, .. } => {
                let id = before.as_ref().map(|m| m.id);
                id.is_none_or(|id| draft.project.media(id) == before.as_deref())
            }
            Change::Timeline {
                before: None,
                after: Some(after),
            } => draft.project.timeline(after.id).is_none(),
            _ => false,
        };
        if !fits {
            return Err(changed_since());
        }
        play(&mut draft.project, &[change]);
        Ok(self.finish(&mut open, draft, Author::Person, title, Made::default()))
    }

    /// Several changes that belong together, such as a new edit and what was in it.
    fn play_all(&self, changes: Vec<Change>, title: &str) -> Result<Done, Refused> {
        let mut open = self.lock();
        let mut draft = open.draft();
        let taken = matches!(changes.first(), Some(Change::Timeline { after: Some(t), .. }) if draft.project.timeline(t.id).is_some());
        if taken {
            return Err(changed_since());
        }
        play(&mut draft.project, &changes);
        Ok(self.finish(&mut open, draft, Author::Person, title, Made::default()))
    }

    // ---- The person's hand ----

    pub fn set_dragging(&self, dragging: bool) {
        self.lock().dragging_since = if dragging { Some(Instant::now()) } else { None };
        self.hand.notify_all();
    }

    /// Wait until the person is not dragging. False if they still are after `longest`.
    pub fn wait_for_hand(&self, longest: Duration) -> bool {
        let until = Instant::now() + longest;
        let mut open = self.lock();
        while still_dragging(&open, Instant::now()) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            open = self
                .hand
                .wait_timeout(open, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }

    // ---- What the app learned about the files. Not part of undo. ----

    /// `loudness` is for the whole file, and is kept when None.
    pub fn heard(&self, media: MediaId, part: HeardPart, loudness: Option<Vec<u8>>) {
        let mut open = self.lock();
        let mut speech = open
            .library
            .speech
            .get(&media)
            .map(|s| s.as_ref().clone())
            .unwrap_or_default();
        speech.put(&part);
        if let Some(loudness) = loudness {
            speech.loudness = loudness;
        }
        let speech = Arc::new(speech);
        open.library.speech.insert(media, speech.clone());
        self.saver.words(media, speech);
        self.tell(Event::Heard { media, part });
    }

    /// The sounds that come with the app. Set once, right after opening.
    pub fn set_sounds(&self, sounds: Arc<Vec<LibrarySound>>) {
        self.lock().library.sounds = sounds;
    }

    /// Forget the words, to write them down again.
    pub fn forget_speech(&self, media: MediaId) {
        self.lock().library.speech.remove(&media);
        self.saver.words(media, Arc::new(Speech::default()));
        self.tell(Event::Reopened);
    }

    pub fn learn(&self, media: MediaId, facts: Facts) {
        let mut open = self.lock();
        open.library.facts.insert(media, facts);
        self.saver.facts(open.library.facts.clone());
        self.tell(Event::Facts { media, facts });
    }

    // ---- Saving ----

    pub fn save_state(&self) -> SaveState {
        self.saver.state()
    }

    /// Wait until everything so far is on the disk. Not for the thread that answers the page.
    pub fn wait_until_saved(&self) -> SaveState {
        self.saver.wait()
    }

    /// Write the whole project and shorten the log. Call it when the app closes.
    pub fn save_whole(&self) {
        // Handed over while the lock is held, so that no step slips in between what is written and
        // the line it claims to hold.
        let open = self.lock();
        self.saver.whole(open.to_save());
    }

    /// Bin entries that are over 30 days old go. A step of its own, so even this can be undone.
    fn clear_old_bin(&self) {
        let limit = seconds_now().saturating_sub(BIN_DAYS * 24 * 60 * 60);
        if !self.lock().project.bin.iter().any(|b| b.time < limit) {
            return;
        }
        // Nothing to do on failure: they are looked at again at the next start.
        let _ = self.edit_with("Cleared old items from the bin", |draft| {
            draft.project.bin.retain(|b| b.time >= limit);
            Ok(Made::default())
        });
    }
}

impl Open {
    fn draft(&self) -> Draft {
        Draft {
            project: self.project.as_ref().clone(),
            library: self.library.clone(),
            version: self.version,
            original: self.project.clone(),
        }
    }

    fn history(&self) -> History {
        let steps = self.steps.iter().map(|s| HistoryStep {
            number: s.number,
            by: s.by,
            title: s.title.clone(),
            time: s.time,
        });
        History {
            steps: steps.collect(),
            now: self.now,
            kept: self.kept,
        }
    }

    fn unkept_steps(&self) -> Vec<Step> {
        self.steps
            .iter()
            .filter(|s| s.number > self.kept && s.number <= self.now)
            .cloned()
            .collect()
    }

    fn to_save(&self) -> Saved {
        Saved {
            project: self.project.clone(),
            now: self.now,
            kept: self.kept,
            line: 0,
        }
    }
}

/// Whether a change is about what is in this timeline, not the timeline's settings.
fn in_timeline(change: &Change, id: editor_core::TimelineId) -> bool {
    matches!(change, Change::Clip { timeline, .. } | Change::ClipOrder { timeline, .. } | Change::Item { timeline, .. } if *timeline == id)
}

/// The changes that lead from one step to another, back or forth.
fn changes_between(steps: &[Step], from: u64, to: u64) -> Vec<Change> {
    if to < from {
        let undone = steps
            .iter()
            .rev()
            .filter(|s| s.number <= from && s.number > to);
        undone.flat_map(|s| reversed(&s.changes)).collect()
    } else {
        let redone = steps.iter().filter(|s| s.number > from && s.number <= to);
        redone.flat_map(|s| s.changes.clone()).collect()
    }
}

/// The slices of `now` with one change of slices played on them, from `from` to `to`: a slice listed is
/// put in, one taken out is taken out, a changed one gets only the parts that changed and were not
/// changed again later, and the ones that moved take the order of `to`. Everything else stays as it is now.
///
/// A slice is not taken out if it has clips or was changed after: that would leave clips in a slice that
/// is gone, or lose what was done to it since.
fn merge_slices(
    now: &Timeline,
    from: &Timeline,
    to: &Timeline,
) -> Result<Vec<editor_core::Slice>, Refused> {
    let mut slices = now.slices.clone();
    for gone in from.slices.iter().filter(|s| to.slice(s.id).is_none()) {
        let Some(is) = now.slice(gone.id) else {
            continue;
        };
        if now.main.iter().any(|c| c.slice == Some(gone.id)) {
            return Err(refused(
                "slice_has_clips",
                format!(
                    "\"{}\" has footage in it now, so it stays. Drop it instead, or take its footage out first.",
                    is.name
                ),
            ));
        }
        if is != gone {
            return Err(refused(
                "slice_changed_since",
                format!(
                    "\"{}\" was changed after it was listed, so it stays. Drop it instead.",
                    is.name
                ),
            ));
        }
        slices.retain(|s| s.id != gone.id);
    }
    for (place, slice) in to.slices.iter().enumerate() {
        match (
            from.slice(slice.id),
            slices.iter_mut().find(|s| s.id == slice.id),
        ) {
            (Some(was), Some(is)) => {
                if was.name != slice.name && is.name == was.name {
                    is.name = slice.name.clone();
                }
                if was.why != slice.why && is.why == was.why {
                    is.why = slice.why.clone();
                }
                if was.source != slice.source && is.source == was.source {
                    is.source = slice.source;
                }
                if was.state != slice.state && is.state == was.state {
                    is.state = slice.state;
                }
                if was.by_hand != slice.by_hand && is.by_hand == was.by_hand {
                    is.by_hand = slice.by_hand.clone();
                }
            }
            (None, None) => {
                // After the one before it in `to`, or first.
                let after = to.slices[..place]
                    .iter()
                    .rev()
                    .find_map(|b| slices.iter().position(|s| s.id == b.id));
                slices.insert(after.map_or(0, |i| i + 1), slice.clone());
            }
            _ => {}
        }
    }
    // A move: the slices of `to` take its order, in the places they have now.
    let order = |t: &Timeline| -> Vec<editor_core::SliceId> {
        t.slices
            .iter()
            .map(|s| s.id)
            .filter(|id| from.slice(*id).is_some() && to.slice(*id).is_some())
            .collect()
    };
    if order(from) != order(to) {
        let wanted: Vec<_> = to.slices.iter().map(|s| s.id).collect();
        let places: Vec<usize> = (0..slices.len())
            .filter(|i| wanted.contains(&slices[*i].id))
            .collect();
        let in_order: Vec<editor_core::Slice> = wanted
            .iter()
            .filter_map(|id| slices.iter().find(|s| s.id == *id).cloned())
            .collect();
        for (i, slice) in places.into_iter().zip(in_order) {
            slices[i] = slice;
        }
    }
    Ok(slices)
}

fn changed_since() -> Refused {
    refused(
        "changed_since",
        "This was changed again later. Use History to go back.",
    )
}

/// Add up what several commands made.
pub fn add(all: &mut Made, more: Made) {
    all.media.extend(more.media);
    all.timelines.extend(more.timelines);
    all.clips.extend(more.clips);
    all.items.extend(more.items);
    all.slices.extend(more.slices);
    all.notes.extend(more.notes);
    all.left_alone.extend(more.left_alone);
}

pub fn seconds_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Drop for Desk {
    fn drop(&mut self) {
        // Everything waiting is written first. Only then is it a good ending.
        self.saver.finish();
        let _ = std::fs::remove_file(self.folder.join(RUNNING));
    }
}
