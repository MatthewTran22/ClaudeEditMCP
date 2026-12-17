//! Runs Claude's scripts, and asks for a permit before a new video is made.
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use protocol::{FromApp, MOST_JOBS, Outcome, Part, PermitJob};

use crate::lab::{Clip, Reply, Trouble};
use crate::script::Seen;
use crate::store::{Job, Stage, now};
use crate::{Helper, lab, lock, script};

/// Looks in a row at which nothing is happening, before we call a video failed
const QUIET_LOOKS: u32 = 5;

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
            Ok(reply) => say(Outcome::Failed, reply.text()),
            Err(Trouble::Off) => say(Outcome::EditorOff, ""),
            Err(Trouble::Broke) => say(
                Outcome::Failed,
                "The editor stopped in the middle. Open it again and check the state of the project with status().",
            ),
        }
    }
}

/// The clips of a project, tried again for a moment, because the editor may be writing the file.
async fn look(folder: &str) -> Option<Vec<Seen>> {
    for _ in 0..5 {
        if let Some(clips) = script::clips(folder) {
            return Some(clips);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    None
}

/// Runs the script once, as it is. Which videos it made is read from the project file afterwards, and a permit is
/// asked for those. Without one they are taken out again, and the editor deletes the file when its export ends.
pub async fn execute(helper: &Arc<Helper>, code: &str) -> Done {
    // One script at a time, so two that make the same clip cannot pay for it twice.
    let _turn = helper.script_line.lock().await;
    let folder_before = match helper.lab.folder().await {
        Ok(folder) => folder,
        Err(Trouble::Off) => return say(Outcome::EditorOff, ""),
        Err(Trouble::Broke) => return Err::<Reply, _>(Trouble::Broke).into(),
    };
    let mut before = Vec::new();
    if let Some(folder) = &folder_before {
        match look(folder).await {
            Some(clips) => before = clips,
            None => {
                return say(
                    Outcome::Failed,
                    "Nothing was run, because the project file could not be read just now. Try again.",
                );
            }
        }
    }
    let began = SystemTime::now();
    let run = helper.lab.call("execute", "code", code).await;
    // A script that fails changes nothing. If the editor stopped in the middle, it may have saved just before.
    let may_have_changed = match &run {
        Ok(reply) => reply.worked,
        Err(Trouble::Off) => false,
        Err(Trouble::Broke) => true,
    };
    if !may_have_changed {
        return run.into();
    }
    // The script may have opened another video.
    let folder_after = helper
        .lab
        .folder()
        .await
        .ok()
        .flatten()
        .or(folder_before.clone());
    let Some(folder) = folder_after else {
        return run.into();
    };
    let Some(after) = look(&folder).await else {
        return say(
            Outcome::Failed,
            "The script ran, but the project file could not be read afterwards, so the helper cannot tell which videos it made. Check with status().",
        );
    };
    if folder_before.as_ref() != Some(&folder) {
        // The script opened this video, so there is no file from before. The finished videos that are older than the script were there.
        before = script::older_than(&folder, &after, began);
    }
    let names: Vec<String> = after.iter().map(|c| c.name.clone()).collect();
    let found = {
        let mut store = lock(&helper.store);
        let counted = store.known().remove(&folder).unwrap_or_default();
        let found = script::find(&before, &after, &counted);
        for (from, to) in &found.renamed {
            if let Err(e) = store.rename(&folder, from, to) {
                eprintln!("Could not write down a new name: {e:#}");
            }
        }
        if let Err(e) = store.forget_gone(&folder, &names) {
            eprintln!("Could not write down a deleted clip: {e:#}");
        }
        found
    };
    if found.new.is_empty() {
        return run.into();
    }
    if found.new.len() > MOST_JOBS {
        undo(helper, &found.new).await;
        return say(
            Outcome::Failed,
            format!(
                "One script can make at most {MOST_JOBS} new videos, and this one made {}. None of the new ones were kept. Make them in several scripts.",
                found.new.len()
            ),
        );
    }
    let added = lock(&helper.store).add(&folder, &found.new);
    let jobs = match added {
        Ok(jobs) => jobs,
        Err(e) => {
            undo(helper, &found.new).await;
            return say(
                Outcome::Failed,
                format!("Nothing was made, because the disk could not be written: {e}"),
            );
        }
    };
    // The clip's name stands for what it is made of, because the helper cannot see more than the project file.
    let wanted = jobs
        .iter()
        .map(|j| PermitJob {
            job: j.id.clone(),
            edit: j.clip.clone(),
        })
        .collect();
    match helper.ask_permit(wanted).await {
        None => {
            // It may have been given just before the connection dropped, so say that it is not used.
            jobs.iter().for_each(|j| end(helper, j, Stage::Failed));
            undo(helper, &found.new).await;
            return say(
                Outcome::Failed,
                "Nothing was made, because the connection dropped just before. Try again.",
            );
        }
        Some((false, message)) => {
            for j in &jobs {
                if let Err(e) = lock(&helper.store).remove(&j.id) {
                    eprintln!("Could not forget a job: {e:#}");
                }
            }
            undo(helper, &found.new).await;
            return say(Outcome::NoAccess, message);
        }
        Some((true, _)) => {}
    }
    for job in jobs {
        tokio::spawn(watch(helper.clone(), job));
    }
    run.into()
}

/// Takes videos out that have no permit.
async fn undo(helper: &Helper, names: &[String]) {
    if !helper.lab.delete_clips(names).await {
        eprintln!(
            "Could not take {} videos without a permit out of the project.",
            names.len()
        );
    }
}

/// Write down how a job ended, then tell the bridge. If that fails, it is told at the next connection.
fn end(helper: &Helper, job: &Job, stage: Stage) {
    if let Err(e) = lock(&helper.store).set(&job.id, stage) {
        eprintln!("Could not write down a job: {e:#}");
    }
    helper.send(news(&job.id, stage));
}

pub fn news(id: &str, stage: Stage) -> FromApp {
    let job = id.to_string();
    if stage == Stage::Made {
        FromApp::Finished { job }
    } else {
        FromApp::Failed { job }
    }
}

/// Follows one video until it is finished or has failed. Also used after a restart.
pub async fn watch(helper: Arc<Helper>, first: Job) {
    let mut quiet = 0;
    let mut job = first;
    let stage = loop {
        // The clip may be renamed while it is made. The store knows its name now.
        match lock(&helper.store).job(&job.id) {
            Some(now) => job = now,
            None => return,
        }
        match lab::clip(&job.folder, &job.clip) {
            Clip::Finished => break Stage::Made,
            Clip::Gone => break Stage::Failed,
            Clip::Waiting => {}
        }
        let (busy, problem) = helper.lab.busy_with(&job.folder).await;
        quiet = if busy { 0 } else { quiet + 1 };
        let too_late = now().saturating_sub(job.began) > helper.settings.longest_video.as_secs();
        if problem.contains(&format!("\"{}\"", job.clip)) || quiet >= QUIET_LOOKS || too_late {
            // It may have been finished between the two looks.
            break if matches!(lab::clip(&job.folder, &job.clip), Clip::Finished) {
                Stage::Made
            } else {
                Stage::Failed
            };
        }
        tokio::time::sleep(helper.settings.look_every).await;
    };
    println!(
        "\"{}\" {}",
        job.clip,
        if stage == Stage::Made {
            "is finished"
        } else {
            "was not made, so it costs nothing"
        }
    );
    end(&helper, &job, stage);
}
