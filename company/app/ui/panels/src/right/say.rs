//! The words and small decisions of the right side, kept apart from the drawing so they can be tested.
//! Most are the plain page's, which already did them well.

use editor_core::review::{REDO_ONE, RowKind, UNDO_ONE};
use std::collections::HashMap;

use editor_core::{Command, Frames, MediaId, Project, Ticks, Timeline};
use editor_messages::{
    AssistantState, AssistantStatus, FinishedVideo, History, Job, JobKind, JobState, MediaStatus,
    Request, WordsStatus,
};

/// Footage of an edit whose words are not made: the file and the stretch of it, one for each run of clips.
/// Files with no sound, the app's own sounds and files that are not known yet are left out.
pub fn words_missing(
    project: &Project,
    t: &Timeline,
    statuses: &HashMap<MediaId, MediaStatus>,
) -> Vec<(MediaId, Ticks, Ticks)> {
    let slack = Ticks::from_seconds(0.05);
    let mut out: Vec<(MediaId, Ticks, Ticks)> = Vec::new();
    for clip in t.main.iter().filter(|c| c.is_live()) {
        let Some(id) = clip.media() else { continue };
        let (Some(media), Some(status)) = (project.media(id), statuses.get(&id)) else {
            continue;
        };
        if !media.kind.has_sound() || status.app_sound {
            continue;
        }
        let (from, to) = (clip.start, clip.end(t.rate));
        let made = matches!(status.words, WordsStatus::Done | WordsStatus::NoSpeech)
            || status
                .words_heard
                .iter()
                .any(|h| h.from <= from + slack && h.to + slack >= to);
        if made {
            continue;
        }
        match out.iter_mut().find(|m| m.0 == id && from <= m.2 + slack && to + slack >= m.1) {
            Some(run) => {
                run.1 = run.1.min(from);
                run.2 = run.2.max(to);
            }
            None => out.push((id, from, to)),
        }
    }
    out
}

/// "xqcTest.mp4 0:30:00 to 1:00:00, other.mp4 0:00:10 to 0:02:00"
pub fn words_missing_text(project: &Project, missing: &[(MediaId, Ticks, Ticks)]) -> String {
    missing
        .iter()
        .map(|(id, from, to)| {
            format!(
                "{} {} to {}",
                project.media(*id).map_or("a file", |m| m.name.as_str()),
                editor_core::words::clock(*from),
                editor_core::words::clock(*to)
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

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
    use editor_core::{Clip, ClipId, Media, MediaKind, Rate, Source, Span};
    use editor_messages::PlayFrom;
    use std::sync::Arc;

    fn seconds(s: f64) -> Ticks {
        Ticks::from_seconds(s)
    }

    fn stream_project() -> (Project, Timeline) {
        let mut project = Project::new("t");
        project.media.push(Arc::new(Media {
            id: MediaId(2),
            name: "xqcTest.mp4".into(),
            path: "x.mp4".into(),
            fingerprint: "f".into(),
            kind: MediaKind::Video {
                length: seconds(30_000.0),
                rate: Rate::THIRTY,
                width: 1280,
                height: 720,
                has_sound: true,
            },
            word_fixes: Vec::new(),
        }));
        let mut t = Timeline::new(editor_core::TimelineId(1), "Edit");
        t.captions.on = true;
        // Two clips that touch, in the part of the file nobody asked words for.
        t.main.push(Clip::new(
            ClipId(1),
            Source::Media(MediaId(2)),
            seconds(1800.0),
            Frames(30 * 60),
        ));
        t.main.push(Clip::new(
            ClipId(2),
            Source::Media(MediaId(2)),
            seconds(1860.0),
            Frames(30 * 60),
        ));
        (project, t)
    }

    fn words_status(words: WordsStatus, heard: Vec<Span>) -> HashMap<MediaId, MediaStatus> {
        let mut all = HashMap::new();
        all.insert(
            MediaId(2),
            MediaStatus {
                id: MediaId(2),
                missing: false,
                plays: PlayFrom::Original,
                ready: 100,
                words,
                app_sound: false,
                words_heard: heard,
            },
        );
        all
    }

    #[test]
    fn footage_without_words_is_named_for_the_export_window_and_the_words_tab() {
        let (project, t) = stream_project();
        let none = words_status(WordsStatus::NotStarted, Vec::new());
        let missing = words_missing(&project, &t, &none);
        // Touching clips are one stretch: 30:00 to 32:00.
        assert_eq!(missing, vec![(MediaId(2), seconds(1800.0), seconds(1920.0))]);
        assert_eq!(
            words_missing_text(&project, &missing),
            "xqcTest.mp4 30:00 to 32:00"
        );
        // Words made for the first hour: nothing is missing.
        let made = words_status(
            WordsStatus::Partial { percent: 12 },
            vec![Span {
                from: Ticks::ZERO,
                to: seconds(3600.0),
            }],
        );
        assert!(words_missing(&project, &t, &made).is_empty());
        // Words made for the first 31 minutes only: the second clip is still missing.
        let part = words_status(
            WordsStatus::Partial { percent: 5 },
            vec![Span {
                from: Ticks::ZERO,
                to: seconds(1860.0),
            }],
        );
        assert_eq!(
            words_missing(&project, &t, &part),
            vec![(MediaId(2), seconds(1860.0), seconds(1920.0))]
        );
        // A project from before: the words are all there.
        let old = words_status(WordsStatus::Done, Vec::new());
        assert!(words_missing(&project, &t, &old).is_empty());
    }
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
