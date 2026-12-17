//! The words and small decisions of the right side, kept apart from the drawing so they can be tested.
//! Most are the plain page's, which already did them well.

use editor_core::review::{REDO_ONE, RowKind, UNDO_ONE};
use editor_core::{Command, Frames};
use editor_messages::{
    AssistantState, AssistantStatus, FinishedVideo, History, Job, JobKind, JobState, Request,
};

/// "1:02:03" or "2:03", from seconds.
pub fn clock_seconds(seconds: f64) -> String {
    let s = seconds.max(0.0) as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// The export that is running, if any: its name and percent.
pub fn running_export(jobs: &[Job]) -> Option<(String, u8)> {
    jobs.iter()
        .find(|j| {
            matches!(j.kind, JobKind::Export { .. })
                && matches!(
                    j.state,
                    JobState::Waiting | JobState::Running | JobState::Paused
                )
        })
        .map(|j| (export_name(&j.title).to_string(), j.percent))
}

/// The engine titles an export job "Exporting Highlights"; the window adds its own verb.
pub fn export_name(title: &str) -> &str {
    title.strip_prefix("Exporting ").unwrap_or(title)
}

/// What the slot says, and what stands beside it.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    /// "A new Claude wants to use your editor. Allow?" Nothing it asks for runs before the answer.
    Asking {
        connection: String,
    },
    NotConnected,
    Idle,
    Working {
        line: String,
    },
    Result {
        line: String,
    },
    Failed,
    Paused,
}

/// The state of the slot, with UX.md 8.1 as the table. A question comes first: while it is open
/// nothing else can happen.
pub fn slot(status: &AssistantStatus, export: Option<&(String, u8)>) -> Slot {
    if let Some(waiting) = status.connections.iter().find(|c| !c.allowed) {
        return Slot::Asking {
            connection: waiting.id.clone(),
        };
    }
    // A running export is called an export, whatever Claude says it does.
    if let Some((title, percent)) = export
        && !matches!(status.state, AssistantState::Paused)
    {
        return Slot::Working {
            line: format!("Exporting {title}, {percent}%"),
        };
    }
    match &status.state {
        AssistantState::Paused => Slot::Paused,
        AssistantState::Failed => Slot::Failed,
        AssistantState::Working { doing } => Slot::Working {
            line: match status.changes {
                0 => format!("Claude is working: {doing}"),
                n => format!("Claude is working: {doing}. {n} changes so far"),
            },
        },
        _ if status.changes > 0 => Slot::Result {
            line: match &status.result {
                Some(result) => format!("Claude made {} changes. {result}", status.changes),
                None => format!("Claude made {} changes", status.changes),
            },
        },
        AssistantState::NotConnected => Slot::NotConnected,
        AssistantState::Connected => Slot::Idle,
    }
}

/// The words of the Undo and Redo buttons: what the next press would change.
pub fn undo_hints(history: &History) -> (Option<String>, Option<String>) {
    let undo = history
        .steps
        .iter()
        .rfind(|s| s.number <= history.now)
        .map(|s| format!("Undo: {}", step_words(&s.title)));
    let redo = history
        .steps
        .iter()
        .find(|s| s.number > history.now)
        .map(|s| format!("Redo: {}", step_words(&s.title)));
    (undo, redo)
}

/// Taking one of Claude's changes back is titled with a fixed sentence that says nothing about which.
fn step_words(title: &str) -> &str {
    if title == UNDO_ONE {
        "your last Bring back or Take away"
    } else if title == REDO_ONE {
        "your last Put back or Cut again"
    } else {
        title
    }
}

/// What the button of a change says. Something Claude added is taken away, not brought back.
pub fn change_button(kind: RowKind, undone: bool) -> &'static str {
    match (kind, undone) {
        (RowKind::Cut | RowKind::Removed, false) => "Bring back",
        (RowKind::Cut, true) => "Cut again",
        (RowKind::Removed, true) => "Remove again",
        (RowKind::Added | RowKind::NewTimeline, false) => "Undo this",
        (RowKind::Added | RowKind::NewTimeline, true) => "Put back",
        (RowKind::Changed, false) => "Undo this",
        (RowKind::Changed, true) => "Change again",
    }
}

/// The button of a question the engine refused with this code: what the person may say yes to.
pub fn confirm_label(code: &str) -> Option<&'static str> {
    match code {
        "has_your_changes" => Some("Take mine back too"),
        "in_use" => Some("Remove it and the clips"),
        _ => None,
    }
}

/// The same request again, now with the yes that the refusal asked for.
pub fn confirmed(request: Request) -> Request {
    match request {
        Request::UndoAllByClaude { .. } => Request::UndoAllByClaude { even_mine: true },
        Request::BeforeConnection { connection, .. } => Request::BeforeConnection {
            connection,
            even_mine: true,
        },
        Request::Edit { title, commands } => Request::Edit {
            title,
            commands: commands
                .into_iter()
                .map(|c| match c {
                    Command::RemoveMedia { media, .. } => Command::RemoveMedia {
                        media,
                        with_clips: true,
                    },
                    other => other,
                })
                .collect(),
        },
        other => other,
    }
}

/// True while a finished export is not yet in the list of finished videos: the list is written a moment
/// after the job is done, so one question can come back too early.
pub fn finished_is_behind(jobs: &[Job], finished: &[FinishedVideo]) -> bool {
    jobs.iter().any(|job| match (&job.kind, &job.state) {
        (
            JobKind::Export { .. },
            JobState::Done {
                file: Some(file), ..
            },
        ) => !finished.iter().any(|v| &v.path == file),
        _ => false,
    })
}

/// "14:02", from the hour (0 to 23) and the minute. UX.md writes the History this way.
pub fn clock_24(hour: u32, minute: u32) -> String {
    format!("{hour}:{minute:02}")
}

/// The joins on each side of a moment, for "Previous join" and "Next join". A moment on a join counts
/// as past it, so that pressing Previous twice moves twice.
pub fn neighbour_joins(starts: &[Frames], at: Frames) -> (Option<Frames>, Option<Frames>) {
    let before = starts.iter().rfind(|s| **s < at).copied();
    let after = starts.iter().find(|s| **s > at).copied();
    (before, after)
}

/// Under the preview: the reel's length, and what is left of the recording, if any.
pub fn reel_line(reel_seconds: f64, raw_left_seconds: f64) -> (String, Option<String>) {
    (
        format!("Reel {}", clock_seconds(reel_seconds)),
        (raw_left_seconds >= 1.0).then(|| format!("Raw {} left", clock_seconds(raw_left_seconds))),
    )
}

/// The one line of the export window about footage nobody edited yet. It never stops anyone.
pub fn raw_warning(raw_left_seconds: f64) -> Option<String> {
    (raw_left_seconds >= 1.0).then(|| {
        format!(
            "{} of raw footage is not edited yet. Export makes the reel only.",
            clock_seconds(raw_left_seconds)
        )
    })
}

/// The foot of the export window: "2:19:19 long", or "3 videos, 4:10 long" for all edits. The size is
/// left out: the encoder picks its own rate, so any number would be a guess.
pub fn export_summary(lengths: &[f64]) -> String {
    let total: f64 = lengths.iter().sum();
    match lengths.len() {
        0 => "Nothing chosen".to_string(),
        1 => format!("{} long", clock_seconds(total)),
        n => format!("{n} videos, {} long", clock_seconds(total)),
    }
}

/// "Kitchen fire" becomes a name that is safe for a file.
pub fn file_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) { '-' } else { c })
        .collect();
    let clean = clean.trim().trim_end_matches('.').to_string();
    if clean.is_empty() {
        "Video".into()
    } else {
        clean
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_messages::{Connection, HistoryStep};

    fn status(state: AssistantState, changes: usize) -> AssistantStatus {
        AssistantStatus {
            state,
            address: "http://127.0.0.1:4317/mcp".into(),
            changes,
            result: Some("8:04 is now 2:10".into()),
            connections: vec![Connection {
                id: "a".into(),
                name: "Claude".into(),
                since: 0,
                allowed: true,
            }],
        }
    }

    #[test]
    fn a_claude_that_waits_for_a_yes_comes_before_everything() {
        let mut s = status(AssistantState::Working { doing: "x".into() }, 3);
        s.connections[0].allowed = false;
        assert_eq!(
            slot(&s, None),
            Slot::Asking {
                connection: "a".into()
            }
        );
    }

    #[test]
    fn the_slot_follows_the_table_of_ux() {
        use AssistantState::*;
        assert_eq!(slot(&status(NotConnected, 0), None), Slot::NotConnected);
        assert_eq!(slot(&status(Connected, 0), None), Slot::Idle);
        assert_eq!(slot(&status(Paused, 4), None), Slot::Paused);
        assert_eq!(slot(&status(Failed, 0), None), Slot::Failed);
        assert_eq!(
            slot(&status(Connected, 23), None),
            Slot::Result {
                line: "Claude made 23 changes. 8:04 is now 2:10".into()
            }
        );
        assert_eq!(
            slot(
                &status(
                    Working {
                        doing: "searching words".into()
                    },
                    2
                ),
                None
            ),
            Slot::Working {
                line: "Claude is working: searching words. 2 changes so far".into()
            }
        );
    }

    #[test]
    fn a_running_export_is_called_an_export_unless_paused() {
        let export = ("Highlights".to_string(), 42);
        let working = status(AssistantState::Working { doing: "x".into() }, 0);
        assert_eq!(
            slot(&working, Some(&export)),
            Slot::Working {
                line: "Exporting Highlights, 42%".into()
            }
        );
        assert_eq!(
            slot(&status(AssistantState::Paused, 0), Some(&export)),
            Slot::Paused
        );
    }

    #[test]
    fn undo_names_the_step_and_redo_the_next() {
        let step = |number, title: &str| HistoryStep {
            number,
            by: editor_core::Author::Person,
            title: title.into(),
            time: 0,
        };
        let h = History {
            steps: vec![step(1, "Split"), step(2, "Delete clip")],
            now: 1,
            kept: 0,
        };
        assert_eq!(
            undo_hints(&h),
            (Some("Undo: Split".into()), Some("Redo: Delete clip".into()))
        );
    }

    #[test]
    fn previous_join_goes_back_even_when_standing_on_one() {
        let starts = [Frames(0), Frames(100), Frames(250)];
        assert_eq!(
            neighbour_joins(&starts, Frames(100)),
            (Some(Frames(0)), Some(Frames(250)))
        );
        assert_eq!(
            neighbour_joins(&starts, Frames(0)),
            (None, Some(Frames(100)))
        );
        assert_eq!(
            neighbour_joins(&starts, Frames(300)),
            (Some(Frames(250)), None)
        );
    }

    #[test]
    fn the_export_window_says_how_long() {
        assert_eq!(export_summary(&[8359.4]), "2:19:19 long");
        assert_eq!(export_summary(&[60.0, 30.0]), "2 videos, 1:30 long");
    }

    #[test]
    fn the_time_under_the_preview_names_reel_and_raw() {
        assert_eq!(
            reel_line(190.0, 7269.0),
            ("Reel 3:10".into(), Some("Raw 2:01:09 left".into()))
        );
        assert_eq!(reel_line(190.0, 0.0), ("Reel 3:10".into(), None));
    }

    #[test]
    fn the_export_window_says_once_that_raw_footage_is_left() {
        assert!(raw_warning(0.0).is_none());
        assert_eq!(
            raw_warning(7269.0).unwrap(),
            "2:01:09 of raw footage is not edited yet. Export makes the reel only."
        );
    }

    #[test]
    fn the_history_writes_the_time_on_a_24_hour_clock() {
        assert_eq!(clock_24(0, 5), "0:05");
        assert_eq!(clock_24(14, 2), "14:02");
    }

    #[test]
    fn a_name_is_made_safe_for_a_file() {
        assert_eq!(file_name("a/b: c?"), "a-b- c-");
        assert_eq!(file_name("  ..  "), "Video");
    }

    #[test]
    fn a_refused_undo_all_is_asked_again_with_a_yes() {
        assert_eq!(
            confirm_label("has_your_changes"),
            Some("Take mine back too")
        );
        assert_eq!(
            confirmed(Request::UndoAllByClaude { even_mine: false }),
            Request::UndoAllByClaude { even_mine: true }
        );
    }
}
