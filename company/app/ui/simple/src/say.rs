//! The words and small decisions of the simple window, kept apart from the drawing so they can be tested.

use editor_core::Command;
use editor_core::review::{REDO_ONE, RowKind, UNDO_ONE};
use editor_core::{MediaId, MediaKind, Ticks};
use editor_messages::{
    AssistantState, FinishedVideo, History, Job, JobKind, JobState, Request, address,
};

/// `C:\a\b\..\..\c` becomes `C:\c`. Messages from the engine carry paths built with `..`.
pub fn tidy_path(path: &str) -> String {
    let separator = if path.contains('\\') { '\\' } else { '/' };
    let mut kept: Vec<&str> = Vec::new();
    for part in path.split(['\\', '/']) {
        match part {
            "." => {}
            ".." => match kept.last() {
                Some(last) if *last != ".." && !last.is_empty() && !last.ends_with(':') => {
                    kept.pop();
                }
                // Nothing above a drive or the root: stay there.
                Some(last) if last.is_empty() || last.ends_with(':') => {}
                _ => kept.push(part),
            },
            other => kept.push(other),
        }
    }
    kept.join(&separator.to_string())
}

/// A message with every path in it tidied.
pub fn tidy_message(message: &str) -> String {
    message
        .split(' ')
        .map(|word| {
            if word.contains("..") && (word.contains('\\') || word.contains('/')) {
                tidy_path(word)
            } else {
                word.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The two or three words that stand in a media row for a long words problem.
pub fn words_badge(message: &str) -> &'static str {
    let lower = message.to_lowercase();
    if lower.contains("model") && (lower.contains("missing") || lower.contains("not found")) {
        "Speech model missing"
    } else {
        "Words failed"
    }
}

/// Each different problem once, tidied, in the order first seen.
pub fn problems_once(messages: &[String]) -> Vec<String> {
    let mut once: Vec<String> = Vec::new();
    for message in messages {
        let tidy = tidy_message(message);
        if !once.contains(&tidy) {
            once.push(tidy);
        }
    }
    once
}

/// Each different warning once with how many rows have it. Rows without a warning are skipped.
pub fn warnings_once(warnings: &[Option<String>]) -> Vec<(String, usize)> {
    let mut once: Vec<(String, usize)> = Vec::new();
    for warning in warnings.iter().flatten() {
        match once.iter_mut().find(|(text, _)| text == warning) {
            Some((_, count)) => *count += 1,
            None => once.push((warning.clone(), 1)),
        }
    }
    once
}

/// What the button of a change says. Something Claude added is taken away, not brought back.
pub fn change_button(kind: RowKind, undone: bool) -> &'static str {
    match (kind, undone) {
        (RowKind::Cut | RowKind::Removed, false) => "Bring back",
        (RowKind::Cut, true) => "Cut again",
        (RowKind::Removed, true) => "Remove again",
        (RowKind::Added | RowKind::NewTimeline, false) => "Take away",
        (RowKind::Added | RowKind::NewTimeline, true) => "Put back",
        (RowKind::Changed, false) => "Undo change",
        (RowKind::Changed, true) => "Change again",
    }
}

/// The engine titles an export job "Exporting Highlights". The window adds its own verb, so take that one off.
pub fn export_name(title: &str) -> &str {
    title.strip_prefix("Exporting ").unwrap_or(title)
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

/// What Claude is doing, in a line. A running export is called an export, whatever Claude says it does.
pub fn claude_line(state: &AssistantState, export: Option<&(String, u8)>) -> String {
    if let Some((title, percent)) = export
        && !matches!(state, AssistantState::Paused)
    {
        return format!("Exporting {title}, {percent}%");
    }
    match state {
        AssistantState::NotConnected => "Waiting for Claude to connect".to_string(),
        AssistantState::Connected => "Connected, waiting for work".to_string(),
        AssistantState::Working { doing } => format!("Working: {doing}"),
        AssistantState::Paused => "Paused. Claude can look, but not change anything.".to_string(),
        AssistantState::Failed => "The last script did not work. Nothing was changed.".to_string(),
    }
}

/// "3:14 pm", from the hour (0 to 23) and the minute.
pub fn clock_12(hour: u32, minute: u32) -> String {
    let (shown, half) = match hour {
        0 => (12, "am"),
        1..=11 => (hour, "am"),
        12 => (12, "pm"),
        _ => (hour - 12, "pm"),
    };
    format!("{shown}:{minute:02} {half}")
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

/// A step that took one of Claude's changes back or put it back is titled with a fixed sentence that says
/// nothing about which change. Say what the person did, in the words of the buttons they pressed.
fn step_words(title: &str) -> &str {
    if title == UNDO_ONE {
        "your last Bring back or Take away"
    } else if title == REDO_ONE {
        "your last Put back or Cut again"
    } else {
        title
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

/// True while a finished export is not yet in the list of finished videos. The list is written by another
/// thread a moment after the job is done, so asking once at that moment can come back too early.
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

/// The picture for a media row. None for a sound: it has no picture.
pub fn thumb_address(id: MediaId, kind: &MediaKind) -> Option<String> {
    match kind {
        MediaKind::Video { length, .. } => {
            // One second in skips a black first frame, but never past the end of a short clip.
            let at = Ticks::from_seconds(1.0f64.min(length.seconds() / 2.0).max(0.0));
            Some(address::still(id, at, 160))
        }
        MediaKind::Image { .. } | MediaKind::Loop { .. } => {
            Some(address::still(id, Ticks::ZERO, 160))
        }
        MediaKind::Sound { .. } => None,
    }
}

fn clock(t: Ticks) -> String {
    let s = t.seconds().max(0.0) as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// The kind of a media item, and its length or size: "Video", "2:31:07 · 640x360".
pub fn describe(kind: &MediaKind) -> (&'static str, String) {
    match kind {
        MediaKind::Video {
            length,
            width,
            height,
            ..
        } => ("Video", format!("{} · {width}x{height}", clock(*length))),
        MediaKind::Image { width, height } => ("Image", format!("{width}x{height}")),
        MediaKind::Loop {
            length,
            width,
            height,
        } => ("Gif", format!("{} · {width}x{height}", clock(*length))),
        MediaKind::Sound { length } => ("Sound", clock(*length)),
    }
}

/// A length for a finished video.
pub fn length_text(t: Ticks) -> String {
    clock(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::{Author, Rate};
    use editor_messages::HistoryStep;

    fn export(state: JobState) -> Job {
        Job {
            id: editor_messages::JobId(1),
            kind: JobKind::Export {
                timeline: editor_core::TimelineId(1),
            },
            title: "Exporting Big one".into(),
            percent: 40,
            seconds_left: None,
            state,
        }
    }

    fn finished(path: &str) -> FinishedVideo {
        FinishedVideo {
            id: 1,
            name: "x.mp4".into(),
            path: path.into(),
            length: None,
            time: 0,
            missing: false,
        }
    }

    #[test]
    fn dotdot_paths_are_tidied() {
        assert_eq!(
            tidy_path(r"C:\work\crates\media\..\..\tools\models\turbo.bin"),
            r"C:\work\tools\models\turbo.bin"
        );
        assert_eq!(tidy_path("/a/b/../c"), "/a/c");
        let said = tidy_message(r"speech model is missing: C:\a\b\..\c\turbo.bin (see docs)");
        assert_eq!(
            said,
            r"speech model is missing: C:\a\c\turbo.bin (see docs)"
        );
    }

    #[test]
    fn long_words_problem_becomes_a_badge() {
        assert_eq!(
            words_badge("the speech model is missing: x"),
            "Speech model missing"
        );
        assert_eq!(words_badge("ffmpeg crashed"), "Words failed");
    }

    #[test]
    fn same_problem_is_listed_once() {
        let same = r"speech model is missing C:\a\..\b".to_string();
        let all = problems_once(&[same.clone(), same, "other".into()]);
        assert_eq!(
            all,
            vec![
                r"speech model is missing C:\b".to_string(),
                "other".to_string()
            ]
        );
    }

    #[test]
    fn repeated_warning_is_counted_not_repeated() {
        let w = Some("Two pieces meet".to_string());
        let all = warnings_once(&[w.clone(), None, w, Some("Other".into())]);
        assert_eq!(
            all,
            vec![("Two pieces meet".to_string(), 2), ("Other".to_string(), 1)]
        );
    }

    #[test]
    fn additions_are_taken_away_and_cuts_brought_back() {
        assert_eq!(change_button(RowKind::Added, false), "Take away");
        assert_eq!(change_button(RowKind::Added, true), "Put back");
        assert_eq!(change_button(RowKind::Cut, false), "Bring back");
        assert_eq!(change_button(RowKind::Cut, true), "Cut again");
    }

    #[test]
    fn export_is_called_exporting() {
        let jobs = [export(JobState::Running)];
        let running = running_export(&jobs);
        let state = AssistantState::Working {
            doing: "looking".into(),
        };
        assert_eq!(
            claude_line(&state, running.as_ref()),
            "Exporting Big one, 40%"
        );
        assert_eq!(claude_line(&state, None), "Working: looking");
    }

    #[test]
    fn the_word_exporting_is_said_once() {
        assert_eq!(export_name("Exporting Test cut"), "Test cut");
        assert_eq!(export_name("Test cut"), "Test cut");
    }

    #[test]
    fn taking_a_change_back_has_a_hint_that_means_something() {
        let step = |number, title: &str| HistoryStep {
            number,
            by: Author::Person,
            title: title.into(),
            time: 0,
        };
        let history = History {
            steps: vec![step(1, UNDO_ONE)],
            now: 1,
            kept: 0,
        };
        let (undo, _) = undo_hints(&history);
        assert_eq!(
            undo.as_deref(),
            Some("Undo: your last Bring back or Take away")
        );
    }

    #[test]
    fn a_question_has_a_yes_and_the_yes_is_in_the_request() {
        assert_eq!(confirm_label("in_use"), Some("Remove it and the clips"));
        assert_eq!(confirm_label("nope"), None);
        let ask = Request::Edit {
            title: "take out a file".into(),
            commands: vec![Command::RemoveMedia {
                media: MediaId(1),
                with_clips: false,
            }],
        };
        assert!(matches!(
            confirmed(ask),
            Request::Edit { commands, .. }
                if matches!(commands[0], Command::RemoveMedia { with_clips: true, .. })
        ));
    }

    #[test]
    fn the_video_comes_first_in_the_narrow_window() {
        // Claude, then the player and the moments, then finished videos, then the files.
        let css = include_str!("../simple.css");
        assert!(css.contains(".simple .watching { order: 2; }"));
        assert!(css.contains(".simple .yours { order: 3; }"));
        assert!(css.contains(".simple .finished { order: 4; }"));
        assert!(css.contains(".simple .media { order: 5; }"));
    }

    #[test]
    fn clock_has_am_pm_and_no_trailing_colon() {
        assert_eq!(clock_12(15, 14), "3:14 pm");
        assert_eq!(clock_12(0, 5), "12:05 am");
        assert_eq!(clock_12(12, 0), "12:00 pm");
    }

    #[test]
    fn undo_and_redo_name_their_step() {
        let step = |number, title: &str| HistoryStep {
            number,
            by: Author::Person,
            title: title.into(),
            time: 0,
        };
        let history = History {
            steps: vec![step(1, "add long.mp4"), step(2, "split")],
            now: 1,
            kept: 0,
        };
        let (undo, redo) = undo_hints(&history);
        assert_eq!(undo.as_deref(), Some("Undo: add long.mp4"));
        assert_eq!(redo.as_deref(), Some("Redo: split"));
        assert_eq!(undo_hints(&History::default()), (None, None));
    }

    #[test]
    fn list_is_behind_until_the_finished_file_is_in_it() {
        let done = export(JobState::Done {
            file: Some("C:/v/a.mp4".into()),
            length: None,
        });
        assert!(finished_is_behind(std::slice::from_ref(&done), &[]));
        assert!(!finished_is_behind(&[done], &[finished("C:/v/a.mp4")]));
        assert!(!finished_is_behind(&[export(JobState::Running)], &[]));
    }

    #[test]
    fn pictures_for_everything_but_sounds() {
        let id = MediaId(3);
        let video = MediaKind::Video {
            length: Ticks::from_seconds(20.0),
            rate: Rate {
                frames: 30,
                seconds: 1,
            },
            width: 640,
            height: 360,
            has_sound: true,
        };
        assert!(thumb_address(id, &video).is_some());
        assert!(
            thumb_address(
                id,
                &MediaKind::Image {
                    width: 1,
                    height: 1
                }
            )
            .is_some()
        );
        let sound = MediaKind::Sound {
            length: Ticks::from_seconds(3.0),
        };
        assert!(thumb_address(id, &sound).is_none());
        assert_eq!(
            describe(&MediaKind::Image {
                width: 1,
                height: 1
            })
            .1,
            "1x1"
        );
    }
}
