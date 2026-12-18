//! One place that answers every request of the page. It only passes things on: no editing happens here.

use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use editor_core::{Command, Refused, refused};
use editor_messages::{ImportTo, Reply, Request, Snapshot};

use crate::window::Clipboard;
use crate::{Engine, find_project, free_folder, recent_that_exist};

impl Engine {
    /// May wait, for a file window for example, so never call it from async code directly.
    pub fn answer(&self, request: Request) -> Result<Reply, Refused> {
        let (name, started) = (kind(&request), std::time::Instant::now());
        let result = self.answer_now(request);
        let slow = started.elapsed().as_millis() > 250;
        match &result {
            Err(problem) => self.log(
                "engine",
                "warn",
                &format!("{name} refused: {}", problem.code),
            ),
            Ok(_) if slow => self.log(
                "engine",
                "info",
                &format!("{name} took {} ms", started.elapsed().as_millis()),
            ),
            Ok(_) => {}
        }
        result
    }

    fn answer_now(&self, request: Request) -> Result<Reply, Refused> {
        let open = self.open();
        let desk = &open.desk;
        match request {
            Request::Everything => return Ok(Reply::Everything(Box::new(self.snapshot()))),
            Request::Speech { media } => {
                // The page has no use for the loudness (3 MB for 8 hours): it is not copied at all.
                let speech = desk
                    .now()
                    .library
                    .speech
                    .get(&media)
                    .map(|s| editor_core::library::Speech {
                        words: s.words.clone(),
                        loudness: Vec::new(),
                        quiet: s.quiet.clone(),
                        heard: s.heard.clone(),
                        finished: s.finished,
                    })
                    .unwrap_or_default();
                return Ok(Reply::Speech(Box::new(speech)));
            }

            Request::Edit { title, commands } => {
                return Ok(Reply::Made(desk.edit(&title, &commands)?.made));
            }
            Request::Undo => desk.undo()?,
            Request::Redo => desk.redo()?,
            Request::GoToStep { step } => desk.go_to(step)?,
            Request::Dragging { now } => desk.set_dragging(now),

            Request::Review => return Ok(Reply::Review(desk.review())),
            Request::KeepAll => desk.keep_all(),
            Request::UndoAllByClaude { even_mine } => desk.undo_all_by_claude(even_mine)?,
            Request::BeforeConnection {
                connection,
                even_mine,
            } => {
                let status = self.assistant.get().map(|a| a.status());
                let found =
                    status.and_then(|s| s.connections.into_iter().find(|c| c.id == connection));
                let c = found.ok_or_else(|| {
                    refused("no_such_connection", "That Claude is no longer connected.")
                })?;
                desk.put_back_to(desk.step_before(c.since), even_mine)?
            }
            Request::UndoChange { row } => return Ok(Reply::Made(desk.undo_change(row)?.made)),
            Request::RedoChange { row } => return Ok(Reply::Made(desk.redo_change(row)?.made)),
            Request::BeforeClaude => {
                return Ok(Reply::Project(Box::new(
                    desk.project_before_claude().as_ref().clone(),
                )));
            }
            Request::Assistant(order) => {
                let assistant = self
                    .assistant
                    .get()
                    .ok_or_else(|| refused("no_assistant", "This build has no Claude."))?;
                assistant.order(order);
            }

            Request::PickFiles { to } => {
                let Some(paths) = self.window.pick_files()? else {
                    return Ok(Reply::Done);
                };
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
            Request::Paste {
                timeline,
                at,
                list_only,
            } => {
                let to = if list_only {
                    ImportTo::List
                } else {
                    ImportTo::Lane {
                        timeline,
                        lane: editor_core::LaneKind::Overlay,
                        at,
                    }
                };
                return match self.window.clipboard()? {
                    Clipboard::Files(paths) => self.import(&paths, &to),
                    Clipboard::Picture(png) => self.import(&[self.keep_picture(&png)?], &to),
                    Clipboard::Empty => Err(refused("nothing_to_paste", "Nothing to paste.")),
                    Clipboard::Ours => {
                        let what = self
                            .copied
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .clone();
                        let what =
                            what.ok_or_else(|| refused("nothing_to_paste", "Nothing to paste."))?;
                        Ok(Reply::Made(
                            desk.edit("Paste", &[Command::Paste { timeline, at, what }])?
                                .made,
                        ))
                    }
                };
            }
            Request::FindFile { media, path } => {
                let path = match path {
                    Some(path) => Some(PathBuf::from(path)),
                    None => self.window.pick_file("Find the missing file")?,
                };
                let Some(path) = path else {
                    return Ok(Reply::Done);
                };
                let found = open.media.probe(&path)?;
                let mut relinks = vec![Command::RelinkMedia {
                    media,
                    path: found.path.clone(),
                    fingerprint: found.fingerprint,
                    kind: found.kind,
                }];
                let mut ids = vec![media];
                // The others that went missing together live in the same folder: find them too.
                for (id, command) in self.neighbours_of(&open, media, &path) {
                    ids.push(id);
                    relinks.push(command);
                }
                let title = if ids.len() == 1 {
                    "Find file".to_string()
                } else {
                    format!("Find {} files", ids.len())
                };
                let mut made = desk.edit(&title, &relinks)?.made;
                if ids.len() > 1 {
                    made.notes.push(format!(
                        "Found {} more files in the same folder.",
                        ids.len() - 1
                    ));
                }
                open.media.new_files(&ids);
                return Ok(Reply::Made(made));
            }
            Request::ShowInFolder { path } => self.window.show_in_folder(Path::new(&path))?,
            Request::OpenFile { path } => self.window.open_file(Path::new(&path))?,
            Request::PickFolder => {
                let folder = self.window.pick_folder()?;
                return Ok(Reply::Folder(
                    folder.map(|f| f.to_string_lossy().to_string()),
                ));
            }

            Request::NewProject { name } => self.switch_to(&free_folder(&self.home, &name))?,
            Request::OpenProject { folder } => {
                let folder = match folder {
                    Some(folder) => Some(PathBuf::from(folder)),
                    None => self.window.pick_folder()?,
                };
                let Some(folder) = folder else {
                    return Ok(Reply::Done);
                };
                // The folder may have been moved since the person last opened it.
                let folder = find_project(&self.home, &folder).ok_or_else(|| {
                    refused("not_a_project", "There is no project in that folder.")
                })?;
                self.switch_to(&folder)?;
            }
            Request::RecentProjects => return Ok(Reply::Recent(recent_that_exist(&self.home))),

            Request::Sounds => return Ok(Reply::Sounds(desk.now().library.sounds.to_vec())),
            Request::LookingAt(what) => open.media.looking_at(what),
            Request::Watching(what) => {
                *self.watching.lock().unwrap_or_else(PoisonError::into_inner) = Some(what);
            }
            Request::Preview { timeline, slice } => {
                return Ok(Reply::Preview(open.media.preview(timeline, slice)?));
            }
            Request::OriginalPlays { media, how } => open.media.original_plays(media, how),
            Request::WriteDownWords { media } => open.media.write_down_words(media)?,
            Request::GetWords { media, from, to } => open.media.ask_words(media, from, to, true)?,
            Request::Export { order } => return Ok(Reply::Job(open.media.export(&order)?)),
            Request::CancelJob { job } => open.media.cancel(job),
            Request::PauseJobs { paused } => open.media.pause(paused),

            Request::Log { level, text } => self.log("page", &level, &text),
            Request::Remember { name, value } => self.remember(&name, &value)?,
            Request::Recall { name } => return Ok(Reply::Remembered(self.recall(&name))),
            Request::Finished => return Ok(Reply::Finished(self.finished())),
            Request::ShowWindow => self.window.show(),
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
            reopened: open.desk.reopened(),
            has_window: self.window.is_real(),
        }
    }
}

impl Engine {
    /// Other missing files that sit in the folder of the one the person just found, under the same
    /// name and with the same fingerprint, so they are certainly the same files.
    fn neighbours_of(
        &self,
        open: &crate::Open,
        found: editor_core::MediaId,
        at: &Path,
    ) -> Vec<(editor_core::MediaId, Command)> {
        let Some(folder) = at.parent() else {
            return Vec::new();
        };
        let project = open.desk.now().project;
        let mut more = Vec::new();
        for other in project
            .media
            .iter()
            .filter(|m| m.id != found && !Path::new(&m.path).exists())
        {
            let Some(name) = Path::new(&other.path).file_name() else {
                continue;
            };
            let Ok(candidate) = open.media.probe(&folder.join(name)) else {
                continue;
            };
            if candidate.fingerprint == other.fingerprint {
                let command = Command::RelinkMedia {
                    media: other.id,
                    path: candidate.path,
                    fingerprint: candidate.fingerprint,
                    kind: candidate.kind,
                };
                more.push((other.id, command));
            }
        }
        more
    }
}

/// The name of the request, for the log. Never its contents: they hold what people say.
fn kind(request: &Request) -> &'static str {
    match request {
        Request::Everything => "Everything",
        Request::Speech { .. } => "Speech",
        Request::Edit { .. } => "Edit",
        Request::Undo => "Undo",
        Request::Redo => "Redo",
        Request::Import { .. } => "Import",
        Request::PickFiles { .. } => "PickFiles",
        Request::Paste { .. } => "Paste",
        Request::FindFile { .. } => "FindFile",
        Request::OpenProject { .. } => "OpenProject",
        Request::NewProject { .. } => "NewProject",
        Request::Export { .. } => "Export",
        Request::Preview { .. } => "Preview",
        Request::Review => "Review",
        Request::Finished => "Finished",
        Request::Assistant(_) => "Assistant",
        _ => "Other",
    }
}
