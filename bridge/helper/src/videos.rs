//! Runs Claude's scripts, and asks for a permit before a new video is made.
use std::sync::Arc;

use protocol::{FromApp, Outcome, Part};

use crate::lab::{Clip, Reply, Trouble};
use crate::store::{Job, Stage, now};
use crate::{Helper, lab, lock, script};

/// Looks in a row at which nothing is happening, before we call a video failed
const QUIET_LOOKS: u32 = 5;

pub struct Done {
    pub outcome: Outcome,
    pub parts: Vec<Part>,
}

pub fn say(outcome: Outcome, text: impl Into<String>) -> Done {
    Done { outcome, parts: vec![Part::Text { text: text.into() }] }
}

impl From<Result<Reply, Trouble>> for Done {
    fn from(result: Result<Reply, Trouble>) -> Done {
        match result {
            Ok(reply) if reply.worked => Done { outcome: Outcome::Worked, parts: reply.parts },
            Ok(reply) => say(Outcome::Failed, script::fix_line_number(&reply.text())),
            Err(Trouble::Off) => say(Outcome::EditorOff, ""),
            Err(Trouble::Broke) => say(Outcome::Failed, "The editor stopped in the middle. Open it again and check the state of the project with status()."),
        }
    }
}

pub async fn execute(helper: &Arc<Helper>, code: &str) -> Done {
    // One script at a time. Two that make the same clip would otherwise pay for it twice.
    let _turn = helper.script_line.lock().await;
    let known = lock(&helper.store).known();
    let first = helper.lab.call("execute", "code", &script::guarded(code, &known, &[])).await;
    let new = match &first {
        Ok(reply) if !reply.worked => script::new_videos(&reply.text()),
        _ => None,
    };
    let Some(new) = new else { return first.into() };

    let added = lock(&helper.store).add(&new.folder, &new.names);
    let jobs = match added {
        Ok(jobs) => jobs,
        Err(e) => return say(Outcome::Failed, format!("Nothing was made, because the disk could not be written: {e}")),
    };
    match helper.ask_permit(jobs.iter().map(|j| j.id.clone()).collect()).await {
        None => {
            // It may have been given just before the connection dropped, so say that it is not used.
            jobs.iter().for_each(|j| end(helper, j, Stage::Failed));
            return say(Outcome::Failed, "Nothing was made, because the connection dropped just before. Try again.");
        }
        Some((false, message)) => {
            for j in &jobs {
                if let Err(e) = lock(&helper.store).remove(&j.id) {
                    eprintln!("Could not forget a job: {e:#}");
                }
            }
            return say(Outcome::NoCredits, message);
        }
        Some((true, _)) => {}
    }
    let second = helper.lab.call("execute", "code", &script::guarded(code, &known, &new.names)).await;
    let failed = match &second {
        Ok(reply) => !reply.worked,
        Err(Trouble::Off) => true,
        Err(Trouble::Broke) => false, // It may have been saved just before. The watcher finds out.
    };
    for job in jobs {
        if failed {
            end(helper, &job, Stage::Failed);
        } else {
            tokio::spawn(watch(helper.clone(), job));
        }
    }
    match &second {
        Ok(reply) if script::new_videos(&reply.text()).is_some() => say(Outcome::Failed, "The script made other clips the second time it ran, so nothing was changed. Give clips fixed names."),
        _ => second.into(),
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
    if stage == Stage::Made { FromApp::Finished { job } } else { FromApp::Failed { job } }
}

/// Follows one video until it is finished or has failed. Also used after a restart.
pub async fn watch(helper: Arc<Helper>, job: Job) {
    let mut quiet = 0;
    let stage = loop {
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
            break if matches!(lab::clip(&job.folder, &job.clip), Clip::Finished) { Stage::Made } else { Stage::Failed };
        }
        tokio::time::sleep(helper.settings.look_every).await;
    };
    println!("\"{}\" {}", job.clip, if stage == Stage::Made { "is finished" } else { "was not made, so it costs nothing" });
    end(&helper, &job, stage);
}
