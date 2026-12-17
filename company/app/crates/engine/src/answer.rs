//! One place that answers every request of the page. It only passes things on: no editing happens here.

use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use editor_core::{Command, Refused, refused};
use editor_messages::{ImportTo, Reply, Request, Snapshot};

use crate::window::Clipboard;
use crate::{Engine, free_folder, read_recent};

impl Engine {
    /// May wait, for a file window for example, so never call it from async code directly.
    pub fn answer(&self, request: Request) -> Result<Reply, Refused> {
        let open = self.open();
        let desk = &open.desk;
        match request {
            Request::Everything => return Ok(Reply::Everything(Box::new(self.snapshot()))),
            Request::Speech { media } => {
                let mut speech = desk.now().library.speech.get(&media).map(|s| s.as_ref().clone()).unwrap_or_default();
                speech.loudness = Vec::new();
                return Ok(Reply::Speech(Box::new(speech)));
            }

            Request::Edit { title, commands } => return Ok(Reply::Made(desk.edit(&title, &commands)?.made)),
            Request::Undo => desk.undo()?,
            Request::Redo => desk.redo()?,
            Request::GoToStep { step } => desk.go_to(step)?,
            Request::Dragging { now } => desk.set_dragging(now),

            Request::Review => return Ok(Reply::Review(desk.review())),
            Request::KeepAll => desk.keep_all(),
            Request::UndoAllByClaude { even_mine } => desk.undo_all_by_claude(even_mine)?,
            Request::UndoChange { row } => return Ok(Reply::Made(desk.undo_change(row)?.made)),
            Request::RedoChange { row } => return Ok(Reply::Made(desk.redo_change(row)?.made)),
            Request::BeforeClaude => return Ok(Reply::Project(Box::new(desk.project_before_claude().as_ref().clone()))),
            Request::Assistant(order) => {
                let assistant = self.assistant.get().ok_or_else(|| refused("no_assistant", "This build has no Claude."))?;
                assistant.order(order);
            }

            Request::PickFiles { to } => {
                let Some(paths) = self.window.pick_files()? else { return Ok(Reply::Done) };
                return self.import(&paths, &to);
            }
            Request::Import { paths, to } => {
                let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
                return self.import(&paths, &to);
            }
            Request::Copy { what } => {
                *self.copied.lock().unwrap_or_else(PoisonError::into_inner) = Some(what);
                self.window.mark_clipboard();
            }
            Request::Paste { timeline, at, list_only } => {
                let to = if list_only { ImportTo::List } else { ImportTo::Lane { timeline, lane: editor_core::LaneKind::Overlay, at } };
                return match self.window.clipboard()? {
                    Clipboard::Files(paths) => self.import(&paths, &to),
                    Clipboard::Picture(png) => self.import(&[self.keep_picture(&png)?], &to),
                    Clipboard::Empty => Err(refused("nothing_to_paste", "Nothing to paste.")),
                    Clipboard::Ours => {
                        let what = self.copied.lock().unwrap_or_else(PoisonError::into_inner).clone();
                        let what = what.ok_or_else(|| refused("nothing_to_paste", "Nothing to paste."))?;
                        Ok(Reply::Made(desk.edit("Paste", &[Command::Paste { timeline, at, what }])?.made))
                    }
                };
            }
            Request::FindFile { media, path } => {
                let path = match path {
                    Some(path) => Some(PathBuf::from(path)),
                    None => self.window.pick_file("Find the missing file")?,
                };
                let Some(path) = path else { return Ok(Reply::Done) };
                let found = open.media.probe(&path)?;
                let relink = Command::RelinkMedia { media, path: found.path, fingerprint: found.fingerprint, kind: found.kind };
                let made = desk.edit("Find file", &[relink])?.made;
                open.media.new_files(&[media]);
                return Ok(Reply::Made(made));
            }
            Request::ShowInFolder { path } => self.window.show_in_folder(Path::new(&path))?,
            Request::OpenFile { path } => self.window.open_file(Path::new(&path))?,
            Request::PickFolder => {
                let folder = self.window.pick_folder()?;
                return Ok(Reply::Folder(folder.map(|f| f.to_string_lossy().to_string())));
            }

            Request::NewProject { name } => self.switch_to(&free_folder(&self.home, &name))?,
            Request::OpenProject { folder } => {
                let folder = match folder {
                    Some(folder) => Some(PathBuf::from(folder)),
                    None => self.window.pick_folder()?,
                };
                let Some(folder) = folder else { return Ok(Reply::Done) };
                if !folder.join("project.json").exists() {
                    return Err(refused("not_a_project", "There is no project in that folder."));
                }
                self.switch_to(&folder)?;
            }
            Request::RecentProjects => return Ok(Reply::Recent(read_recent(&self.home))),

            Request::Sounds => return Ok(Reply::Sounds(desk.now().library.sounds.to_vec())),
            Request::LookingAt(what) => open.media.looking_at(what),
            Request::OriginalPlays { media, how } => open.media.original_plays(media, how),
            Request::WriteDownWords { media } => open.media.write_down_words(media)?,
            Request::Export { order } => return Ok(Reply::Job(open.media.export(&order)?)),
            Request::CancelJob { job } => open.media.cancel(job),
            Request::PauseJobs { paused } => open.media.pause(paused),

            Request::Log { level, text } => eprintln!("page {level}: {text}"),
        }
        Ok(Reply::Done)
    }

    fn snapshot(&self) -> Snapshot {
        let open = self.open();
        let now = open.desk.now();
        Snapshot {
            version: now.version,
            project: now.project,
            folder: open.desk.folder().to_string_lossy().to_string(),
            history: open.desk.history(),
            facts: now.library.facts,
            media: open.media.statuses(),
            jobs: open.media.jobs(),
            saved: open.desk.save_state(),
            assistant: self.assistant.get().map(|a| a.status()),
            reopened: None,
        }
    }
}
