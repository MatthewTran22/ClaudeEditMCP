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
use editor_core::review::{ReviewRow, RowId, rows};
use editor_core::{Command, Facts, HeardPart, Library, LibrarySound, Made, MediaId, Project, Refused, Span, Speech, apply, refused};
use editor_messages::{Event, History, HistoryStep, SaveState};
use tokio::sync::broadcast;

use files::{LogLine, Saved};
use save::Saver;

pub type Events = broadcast::Sender<Event>;

pub struct Desk {
    folder: PathBuf,
    open: Mutex<Open>,
    /// Signalled when the person lets go of a drag.
    hand: Condvar,
    events: Events,
    saver: Saver,
    /// Held for as long as the project is open, so a second copy of the app cannot open it too.
    _folder_lock: std::fs::File,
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
    dragging: bool,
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
        std::fs::create_dir_all(folder).map_err(|e| refused("cannot_open", format!("Can't use {}: {e}", folder.display())))?;
        let folder_lock = files::lock(folder)?;
        let opened = files::read(folder, name)?;
        let saver = Saver::start(folder, opened.last_line, events.clone())?;
        let open = Open {
            project: Arc::new(opened.project),
            library: opened.library,
            last_number: opened.steps.iter().map(|s| s.number).max().unwrap_or(0).max(opened.now),
            steps: opened.steps,
            now: opened.now,
            kept: opened.kept,
            version: 1,
            dragging: false,
        };
        let desk = Desk { folder: folder.to_path_buf(), open: Mutex::new(open), hand: Condvar::new(), events, saver, _folder_lock: folder_lock };
        desk.save_whole();
        Ok(desk)
    }

    fn lock(&self) -> MutexGuard<'_, Open> {
        // Edits are made on a copy and swapped in, so the project is whole even if a thread died here.
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Cheap: nothing is copied but a few pointers.
    pub fn now(&self) -> Now {
        let open = self.lock();
        Now { project: open.project.clone(), library: open.library.clone(), version: open.version, step: open.now }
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
            let by = By { time: seconds_now(), ..By::PERSON };
            for command in commands {
                add(&mut made, apply(&mut draft.project, &draft.library, by, command)?);
            }
            Ok(made)
        })
    }

    /// The same, for edits whose later commands need names made by earlier ones, such as adding a file
    /// and putting it on Main. `change` runs under the lock, so it must be quick.
    pub fn edit_with(&self, title: &str, change: impl FnOnce(&mut Draft) -> Result<Made, Refused>) -> Result<Done, Refused> {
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
            return Err(refused("not_saved", format!("The project cannot be saved, so nothing was changed. {message}")));
        }
        let mut open = self.lock();
        if open.version != draft.version || open.dragging {
            return Err(refused("moved_on", "The person changed something meanwhile."));
        }
        Ok(self.finish(&mut open, draft, Author::Claude, title, made))
    }

    fn finish(&self, open: &mut Open, draft: Draft, by: Author, title: &str, made: Made) -> Done {
        let changes = compare(&draft.original, &draft.project);
        if changes.is_empty() {
            return Done { step: open.now, version: open.version, made };
        }
        open.last_number += 1;
        let step = Step { number: open.last_number, on_top_of: open.now, by, title: title.into(), time: seconds_now(), changes, next_id: draft.project.next_id };
        let now = open.now;
        open.steps.retain(|s| s.number <= now);
        open.steps.push(step.clone());
        open.now = step.number;
        open.project = Arc::new(draft.project);
        let changes = step.changes.clone();
        self.saver.line(LogLine::Step(Box::new(step)));
        if open.steps.len() % 200 == 0 {
            self.saver.whole(open.to_save());
        }
        self.announce(open, by, title, changes, made.notes.clone());
        Done { step: open.now, version: open.version, made }
    }

    fn announce(&self, open: &mut Open, by: Author, title: &str, changes: Vec<Change>, notes: Vec<String>) {
        open.version += 1;
        let next_id = open.project.next_id;
        self.tell(Event::Changed { version: open.version, by, title: title.into(), changes, next_id, history: open.history(), notes });
    }

    // ---- History ----

    pub fn undo(&self) -> Result<(), Refused> {
        let mut open = self.lock();
        let to = open.steps.iter().rev().find(|s| s.number <= open.now).map(|s| s.on_top_of);
        let to = to.ok_or_else(|| refused("nothing_to_undo", "Nothing to undo."))?;
        self.go(&mut open, to);
        Ok(())
    }

    pub fn redo(&self) -> Result<(), Refused> {
        let mut open = self.lock();
        let to = open.steps.iter().find(|s| s.number > open.now).map(|s| s.number);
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

    // ---- Claude's changes ----

    /// The steps in force since "Keep all", and the project, for `review::rows`.
    pub fn review(&self) -> Vec<ReviewRow> {
        let open = self.lock();
        let (project, library, steps) = (open.project.clone(), open.library.clone(), open.unkept_steps());
        drop(open);
        rows(&project, &library, &steps)
    }

    pub fn keep_all(&self) {
        let mut open = self.lock();
        open.kept = open.now;
        self.saver.line(LogLine::KeptUpTo(open.kept));
        self.announce(&mut open, Author::Person, "Keep all", Vec::new(), Vec::new());
    }

    /// The project before Claude's first change since "Keep all", and how many steps of the person's own
    /// came after it. None when Claude changed nothing.
    fn before_claude(open: &Open) -> Option<(u64, usize)> {
        let steps = open.unkept_steps();
        let first = steps.iter().position(|s| s.by == Author::Claude)?;
        let mine = steps[first..].iter().filter(|s| s.by == Author::Person).count();
        Some((steps[first].on_top_of, mine))
    }

    pub fn project_before_claude(&self) -> Arc<Project> {
        let open = self.lock();
        let Some((step, _)) = Self::before_claude(&open) else { return open.project.clone() };
        let mut project = open.project.as_ref().clone();
        play(&mut project, &changes_between(&open.steps, open.now, step));
        Arc::new(project)
    }

    pub fn undo_all_by_claude(&self, even_mine: bool) -> Result<(), Refused> {
        let mut open = self.lock();
        let (step, mine) = Self::before_claude(&open).ok_or_else(|| refused("nothing_to_undo", "Claude changed nothing."))?;
        if mine > 0 && !even_mine {
            let changes = if mine == 1 { "1 change".to_string() } else { format!("{mine} changes") };
            return Err(refused("has_your_changes", format!("This also takes back {changes} you made.")));
        }
        self.go(&mut open, step);
        Ok(())
    }

    /// Take back one row of Review as a step of its own.
    pub fn undo_change(&self, row: RowId) -> Result<Done, Refused> {
        let change = self.change(row)?;
        if let Change::Clip { after: Some(after), .. } = &change
            && after.cut.is_some()
        {
            return self.edit("Bring back", &[Command::BringBack { clips: vec![after.id] }]);
        }
        self.play_one(change.reversed(), "Undo one change")
    }

    pub fn redo_change(&self, row: RowId) -> Result<Done, Refused> {
        let change = self.change(row)?;
        if let Change::Clip { timeline, after: Some(after), .. } = &change
            && let Some(note) = &after.cut
        {
            // The piece may have been glued to its neighbours, so look for the clip that has its footage now.
            let project = self.now().project;
            let t = project.timeline(*timeline).ok_or_else(changed_since)?;
            let span = Span { from: after.start, to: after.end(t.rate) };
            let holds = |c: &&editor_core::Clip| c.is_live() && c.source == after.source && c.start <= span.from && c.end(t.rate) >= span.to;
            let clip = t.clip(after.id).filter(holds).or_else(|| t.main.iter().find(holds)).ok_or_else(changed_since)?;
            return self.edit("Cut again", &[Command::Cut { clip: clip.id, spans: vec![span], why: note.why.clone() }]);
        }
        self.play_one(change, "Redo one change")
    }

    fn change(&self, row: RowId) -> Result<Change, Refused> {
        let open = self.lock();
        let step = open.steps.iter().find(|s| s.number == row.step);
        step.and_then(|s| s.changes.get(row.change)).cloned().ok_or_else(|| refused("no_such_change", "That change is no longer there."))
    }

    /// Only when the thing still looks as it did right after the change.
    fn play_one(&self, change: Change, title: &str) -> Result<Done, Refused> {
        let mut open = self.lock();
        let mut draft = open.draft();
        let fits = match &change {
            Change::Item { timeline, before, .. } => {
                let t = draft.project.timeline(*timeline).ok_or_else(changed_since)?;
                let id = before.as_ref().map(|i| i.id);
                id.is_none_or(|id| t.item(id) == before.as_deref())
            }
            Change::Clip { timeline, before, .. } => {
                let t = draft.project.timeline(*timeline).ok_or_else(changed_since)?;
                let id = before.as_ref().map(|c| c.id);
                id.is_none_or(|id| t.clip(id) == before.as_deref())
            }
            Change::Timeline { .. } => true,
            _ => false,
        };
        if !fits {
            return Err(changed_since());
        }
        play(&mut draft.project, &[change]);
        Ok(self.finish(&mut open, draft, Author::Person, title, Made::default()))
    }

    // ---- The person's hand ----

    pub fn set_dragging(&self, dragging: bool) {
        self.lock().dragging = dragging;
        self.hand.notify_all();
    }

    /// Wait until the person is not dragging. False if they still are after `longest`.
    pub fn wait_for_hand(&self, longest: Duration) -> bool {
        let until = Instant::now() + longest;
        let mut open = self.lock();
        while open.dragging {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            open = self.hand.wait_timeout(open, left).unwrap_or_else(PoisonError::into_inner).0;
        }
        true
    }

    // ---- What the app learned about the files. Not part of undo. ----

    /// `loudness` is for the whole file, and is kept when None.
    pub fn heard(&self, media: MediaId, part: HeardPart, loudness: Option<Vec<u8>>) {
        let mut open = self.lock();
        let mut speech = open.library.speech.get(&media).map(|s| s.as_ref().clone()).unwrap_or_default();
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
        let saved = self.lock().to_save();
        self.saver.whole(saved);
    }
}

impl Open {
    fn draft(&self) -> Draft {
        Draft { project: self.project.as_ref().clone(), library: self.library.clone(), version: self.version, original: self.project.clone() }
    }

    fn history(&self) -> History {
        let steps = self.steps.iter().map(|s| HistoryStep { number: s.number, by: s.by, title: s.title.clone(), time: s.time });
        History { steps: steps.collect(), now: self.now, kept: self.kept }
    }

    fn unkept_steps(&self) -> Vec<Step> {
        self.steps.iter().filter(|s| s.number > self.kept && s.number <= self.now).cloned().collect()
    }

    fn to_save(&self) -> Saved {
        Saved { project: self.project.clone(), now: self.now, kept: self.kept, line: 0 }
    }
}

/// The changes that lead from one step to another, back or forth.
fn changes_between(steps: &[Step], from: u64, to: u64) -> Vec<Change> {
    if to < from {
        let undone = steps.iter().rev().filter(|s| s.number <= from && s.number > to);
        undone.flat_map(|s| reversed(&s.changes)).collect()
    } else {
        let redone = steps.iter().filter(|s| s.number > from && s.number <= to);
        redone.flat_map(|s| s.changes.clone()).collect()
    }
}

fn changed_since() -> Refused {
    refused("changed_since", "This was changed again later. Use History to go back.")
}

/// Add up what several commands made.
pub fn add(all: &mut Made, more: Made) {
    all.media.extend(more.media);
    all.timelines.extend(more.timelines);
    all.clips.extend(more.clips);
    all.items.extend(more.items);
    all.notes.extend(more.notes);
    all.left_alone.extend(more.left_alone);
}

pub fn seconds_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
