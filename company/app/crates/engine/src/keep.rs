//! Small things the engine keeps on disk: settings (the size of the window and of panels), and the
//! list of finished videos of a project.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use editor_core::{Refused, refused};

use editor_messages::{FinishedVideo, Job, JobKind, JobState};

use crate::Engine;

const MOST_NAME: usize = 80;
const MOST_VALUE: usize = 4000;

impl Engine {
    /// Remember a setting. Only a convenience, so a failure to write is not the person's problem.
    pub fn remember(&self, name: &str, value: &str) -> Result<(), Refused> {
        if name.is_empty() || name.len() > MOST_NAME || value.len() > MOST_VALUE {
            return Err(refused("too_big", "That setting is too big to keep."));
        }
        let _one_at_a_time = self
            .settings_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut all = read_settings(&self.home);
        all.insert(name.to_string(), value.to_string());
        let text = serde_json::to_string_pretty(&all)
            .map_err(|e| refused("cannot_write", e.to_string()))?;
        write_whole(&self.home.join("settings.json"), &text)
    }

    pub fn recall(&self, name: &str) -> Option<String> {
        read_settings(&self.home).remove(name)
    }

    /// Finished videos of the open project, newest first. Also says which are gone from the disk.
    pub fn finished(&self) -> Vec<FinishedVideo> {
        // The watcher writes the list a moment after an export is done. A page that asks
        // in between must already see the new video, so write down what is done first.
        let jobs = self.open().media.jobs();
        self.note_finished(&jobs);
        let mut all = read_finished(self.open().desk.folder());
        for video in &mut all {
            video.missing = !Path::new(&video.path).exists();
        }
        all.reverse();
        all
    }

    /// The file behind a finished video, and only that: nothing else on the disk can be asked for.
    pub fn finished_file(&self, id: u32) -> Option<PathBuf> {
        read_finished(self.open().desk.folder())
            .into_iter()
            .find(|v| v.id == id)
            .map(|v| PathBuf::from(v.path))
    }

    /// Called for every list of jobs. Writes down each export that has just finished.
    pub(crate) fn note_finished(&self, jobs: &[Job]) {
        let _one_at_a_time = self
            .settings_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let folder = self.open().desk.folder().to_path_buf();
        let mut all = read_finished(&folder);
        let before = all.len();
        for job in jobs {
            let (
                JobKind::Export { .. },
                JobState::Done {
                    file: Some(file),
                    length,
                },
            ) = (&job.kind, &job.state)
            else {
                continue;
            };
            if all.iter().any(|v| &v.path == file) {
                continue;
            }
            let name = Path::new(file)
                .file_name()
                .map_or(file.clone(), |n| n.to_string_lossy().to_string());
            let id = all.iter().map(|v| v.id).max().unwrap_or(0) + 1;
            all.push(FinishedVideo {
                id,
                name,
                path: file.clone(),
                length: *length,
                time: editor_desk::seconds_now(),
                missing: false,
            });
        }
        if all.len() != before
            && let Ok(text) = serde_json::to_string_pretty(&all)
            && let Err(problem) = write_whole(&folder.join("finished.json"), &text)
        {
            self.log("engine", "warn", &problem.message);
        }
    }
}

fn read_settings(home: &Path) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(home.join("settings.json")).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

fn read_finished(folder: &Path) -> Vec<FinishedVideo> {
    let text = std::fs::read_to_string(folder.join("finished.json")).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

/// Write to a temporary name and rename, so that a crash never leaves half a file.
fn write_whole(path: &Path, text: &str) -> Result<(), Refused> {
    let temporary = path.with_extension("tmp");
    let cannot = |e: std::io::Error| {
        refused(
            "cannot_write",
            format!("Can't write {}: {e}", path.display()),
        )
    };
    std::fs::write(&temporary, text).map_err(cannot)?;
    std::fs::rename(&temporary, path).map_err(cannot)
}
