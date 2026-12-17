//! Runs Claude's scripts for the bridge, and asks for a permit where a video is really made.
//! The helper had to guess which videos a script makes, by running it twice. Here the door asks the
//! permit itself, right before the video starts, so a script runs once.

use std::sync::Arc;

use base64::Engine as _;
use protocol::{FromApp, Outcome, Part, PermitJob};
use tokio::runtime::Handle;

use super::lab::{Reply, Trouble};
use super::store::{Job, Stage};
use super::{Helper, lock};
use crate::door::{self, Who};

pub struct Done {
    pub outcome: Outcome,
    pub parts: Vec<Part>,
}

pub fn say(outcome: Outcome, text: impl Into<String>) -> Done {
    Done {
        outcome,
        parts: vec![Part::Text { text: text.into() }],
    }
}

impl From<Result<Reply, Trouble>> for Done {
    fn from(result: Result<Reply, Trouble>) -> Done {
        match result {
            Ok(reply) if reply.worked => Done {
                outcome: Outcome::Worked,
                parts: reply.parts,
            },
            Ok(reply) => Done {
                outcome: Outcome::Failed,
                parts: reply.parts,
            },
            Err(Trouble::Off) => say(Outcome::EditorOff, ""),
            Err(Trouble::Broke) => say(
                Outcome::Failed,
                "The editor stopped in the middle. Look at project() to see where things stand.",
            ),
        }
    }
}

pub async fn execute(helper: &Arc<Helper>, code: &str) -> Done {
    // One script at a time. Two that make the same video would otherwise pay for it twice.
    let _turn = helper.script_line.lock().await;
    let claude = helper.settings.lab.claude.clone();
    let permit = Arc::new(Permit {
        helper: helper.clone(),
        handle: Handle::current(),
    });
    let code = code.to_string();
    let answer = tokio::task::spawn_blocking(move || {
        door::run_script_as(&claude, &Who::bridge(permit), &code)
    })
    .await;
    let Ok(answer) = answer else {
        return say(Outcome::Failed, "The editor stopped in the middle.");
    };
    let mut parts = vec![Part::Text {
        text: answer.text.clone(),
    }];
    for jpeg in &answer.pictures {
        parts.push(Part::Picture {
            data: base64::engine::general_purpose::STANDARD.encode(jpeg),
            kind: "image/jpeg".into(),
        });
    }
    let outcome = match &answer.receipt.outcome {
        crate::Outcome::Failed(problem) if problem.code == "no_access" => Outcome::NoAccess,
        crate::Outcome::Failed(_) => Outcome::Failed,
        _ => Outcome::Worked,
    };
    Done { outcome, parts }
}

/// Write down how a job ended, then tell the bridge. If that fails, it is told at the next connection.
pub fn end(helper: &Helper, job: &Job, stage: Stage) {
    if let Err(e) = lock(&helper.store).set(&job.id, stage) {
        eprintln!("Could not write down a job: {e:#}");
    }
    helper.send(news(&job.id, stage));
}

/// After a crash: is the finished video of this job in the project's exports folder? A video is moved
/// there only when it is complete, and a job never reuses a file that was there before it began.
pub fn video_is_there(job: &Job) -> bool {
    let clean: String = job
        .clip
        .chars()
        .map(|c| {
            if r#"<>:"/\|?*"#.contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim().trim_end_matches('.');
    let clean = if clean.is_empty() { "Edit" } else { clean };
    let Ok(entries) = std::fs::read_dir(std::path::Path::new(&job.folder).join("exports")) else {
        return false;
    };
    entries.filter_map(Result::ok).any(|entry| {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(stem) = name.strip_suffix(".mp4") else {
            return false;
        };
        let ours = stem == clean
            || stem
                .strip_prefix(clean)
                .and_then(|rest| rest.strip_prefix(' '))
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        let made = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        ours && made + 2 >= job.began && entry.metadata().is_ok_and(|m| m.len() > 0)
    })
}

pub fn news(id: &str, stage: Stage) -> FromApp {
    let job = id.to_string();
    if stage == Stage::Made {
        FromApp::Finished { job }
    } else {
        FromApp::Failed { job }
    }
}

/// What the door asks before a video is made, and tells when it is made or has failed.
struct Permit {
    helper: Arc<Helper>,
    handle: Handle,
}

impl door::Permit for Permit {
    fn ask(&self, videos: &[door::Wanted]) -> Result<Vec<String>, String> {
        let folder = self
            .helper
            .settings
            .lab
            .claude
            .engine
            .open()
            .desk
            .folder()
            .to_string_lossy()
            .to_string();
        // Written down before the permit is asked for, so a crash cannot lose a video.
        let names: Vec<String> = videos.iter().map(|v| v.name.clone()).collect();
        let added = lock(&self.helper.store).add(&folder, &names);
        let jobs = added
            .map_err(|e| format!("Nothing was made, because the disk could not be written: {e}"))?;
        let ids: Vec<String> = jobs.iter().map(|j| j.id.clone()).collect();
        // The bridge knows a video by what it is made of, so a renamed copy is not a new video.
        let wanted = jobs
            .iter()
            .zip(videos)
            .map(|(j, v)| PermitJob {
                job: j.id.clone(),
                edit: v.edit.clone(),
            })
            .collect();
        match self.handle.block_on(self.helper.ask_permit(wanted)) {
            None => {
                // It may have been given just before the connection dropped, so say that it is not used.
                jobs.iter()
                    .for_each(|j| end(&self.helper, j, Stage::Failed));
                Err(
                    "Nothing was made, because the connection dropped just before. Try again."
                        .into(),
                )
            }
            Some((false, message)) => {
                for j in &jobs {
                    if let Err(e) = lock(&self.helper.store).remove(&j.id) {
                        eprintln!("Could not forget a job: {e:#}");
                    }
                }
                Err(message)
            }
            Some((true, _)) => Ok(ids),
        }
    }

    fn done(&self, jobs: &[String], made: bool) {
        let open: Vec<Job> = lock(&self.helper.store)
            .jobs()
            .iter()
            .filter(|j| j.stage == Stage::Open && jobs.contains(&j.id))
            .cloned()
            .collect();
        for job in open {
            end(
                &self.helper,
                &job,
                if made { Stage::Made } else { Stage::Failed },
            );
        }
    }
}
