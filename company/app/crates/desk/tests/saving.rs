//! Saving: a crash at any byte opens at the last whole step, a bad ending is told about, and everything
//! can be put back to a given step.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use editor_core::review::{REDO_ONE, UNDO_ONE};
use editor_core::*;
use editor_desk::Desk;

fn open(folder: &Path) -> Result<Desk, Refused> {
    Desk::open(folder, "Test", tokio::sync::broadcast::channel(100).0)
}

fn fresh(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("editor-desk-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

fn video() -> Media {
    let kind = MediaKind::Video {
        length: Ticks::from_seconds(600.0),
        rate: Rate::THIRTY,
        width: 640,
        height: 360,
        has_sound: true,
    };
    Media {
        id: MediaId(0),
        name: "stream.mp4".into(),
        path: "stream.mp4".into(),
        fingerprint: "s".into(),
        kind,
        word_fixes: vec![],
    }
}

/// Edits with letters that take more than one byte, so that a crash can cut one in half.
fn make_steps(desk: &Desk, count: usize) -> Vec<Project> {
    let mut states = vec![desk.now().project.as_ref().clone()];
    for i in 0..count {
        let command = match i {
            0 => Command::AddMedia { media: video() },
            1 => Command::Insert {
                timeline: TimelineId(1),
                pieces: vec![NewPiece {
                    source: Source::Media(MediaId(2)),
                    span: Span {
                        from: Ticks::ZERO,
                        to: Ticks::from_seconds(30.0),
                    },
                }],
                at: InsertAt::End,
                slice: None,
            },
            _ => Command::NewTimeline {
                name: format!("Édit ✓ {i} 日本"),
                shape: Some(Shape::Tall),
            },
        };
        desk.edit("Edit ✓", &[command]).unwrap();
        states.push(desk.now().project.as_ref().clone());
    }
    states
}

fn copy_into(folder: &Path, project_json: &[u8], log: &[u8]) {
    std::fs::create_dir_all(folder).unwrap();
    std::fs::write(folder.join("project.json"), project_json).unwrap();
    std::fs::write(folder.join("steps.jsonl"), log).unwrap();
}

#[test]
fn a_crash_at_any_byte_of_the_log_opens_at_the_last_whole_step() {
    let original = fresh("log");
    let desk = open(&original).unwrap();
    let states = make_steps(&desk, 4);
    desk.wait_until_saved();
    drop(desk);
    let project_json = std::fs::read(original.join("project.json")).unwrap();
    let log = std::fs::read(original.join("steps.jsonl")).unwrap();
    // Where each whole line ends (before its newline).
    let ends: Vec<usize> = log
        .iter()
        .enumerate()
        .filter(|(_, b)| **b == b'\n')
        .map(|(i, _)| i)
        .collect();
    assert_eq!(ends.len(), 4);

    let folder = fresh("log-crash");
    let mut checked = 0;
    for cut in 0..=log.len() {
        let _ = std::fs::remove_dir_all(&folder);
        copy_into(&folder, &project_json, &log[..cut]);
        let desk = open(&folder).unwrap_or_else(|e| panic!("cut at {cut}: {e}"));
        let whole = ends.iter().filter(|end| **end <= cut).count();
        assert_eq!(
            desk.now().project.as_ref(),
            &states[whole],
            "log cut at byte {cut} of {}",
            log.len()
        );
        assert_eq!(desk.history().now, whole as u64);
        let on_a_line_end = cut == 0 || ends.iter().any(|end| *end == cut || end + 1 == cut);
        assert_eq!(
            desk.reopened().is_some(),
            !on_a_line_end,
            "told about it at byte {cut}"
        );
        if !on_a_line_end {
            assert!(
                desk.reopened().unwrap_or_default().contains("last change"),
                "{:?}",
                desk.reopened()
            );
        }
        // The next edit must not be glued to half of the one before.
        if cut % 29 == 0 || ends.iter().any(|e| e.abs_diff(cut) < 2) {
            desk.edit(
                "After the crash",
                &[Command::RenameProject {
                    name: "After".into(),
                }],
            )
            .unwrap();
            let expected = desk.now().project;
            desk.wait_until_saved();
            drop(desk);
            let again = open(&folder).unwrap();
            assert_eq!(
                again.now().project,
                expected,
                "an edit after a crash at byte {cut} was lost"
            );
            assert!(
                again.reopened().is_none(),
                "a good ending at byte {cut}: {:?}",
                again.reopened()
            );
            checked += 1;
        }
    }
    assert!(checked > 10);
    let _ = std::fs::remove_dir_all(&folder);
    let _ = std::fs::remove_dir_all(&original);
}

#[test]
fn a_crash_at_any_byte_of_a_new_project_file_leaves_the_old_one_whole() {
    let original = fresh("json");
    let desk = open(&original).unwrap();
    desk.wait_until_saved();
    let old_project = std::fs::read(original.join("project.json")).unwrap();
    let states = make_steps(&desk, 5);
    desk.save_whole();
    desk.wait_until_saved();
    drop(desk);
    let new_project = std::fs::read(original.join("project.json")).unwrap();
    assert_ne!(old_project, new_project, "the whole project was written");
    let log = std::fs::read(original.join("steps.jsonl")).unwrap();

    let folder = fresh("json-crash");
    for cut in 0..=new_project.len() {
        let _ = std::fs::remove_dir_all(&folder);
        // The program stopped while writing project.json.new, before it was renamed.
        copy_into(&folder, &old_project, &log);
        std::fs::write(
            folder.join("project.json").with_extension("new"),
            &new_project[..cut],
        )
        .unwrap();
        let desk = open(&folder).unwrap_or_else(|e| panic!("cut at {cut}: {e}"));
        assert_eq!(
            desk.now().project.as_ref(),
            states.last().unwrap(),
            "project.json.new cut at byte {cut}"
        );
        assert!(desk.reopened().is_some(), "a half file is a bad ending");
        assert!(
            !folder.join("project.new").exists(),
            "the half file is removed"
        );
    }
    let _ = std::fs::remove_dir_all(&folder);
    let _ = std::fs::remove_dir_all(&original);
}

#[test]
fn a_program_that_just_stopped_is_told_about_and_a_normal_close_is_not() {
    let folder = fresh("ending");
    let desk = open(&folder).unwrap();
    assert!(desk.reopened().is_none());
    make_steps(&desk, 3);
    desk.wait_until_saved();
    // Copy the folder as it is while the program runs: what a crash leaves.
    let crashed = fresh("ending-copy");
    std::fs::create_dir_all(&crashed).unwrap();
    for file in ["project.json", "steps.jsonl", "running"] {
        std::fs::copy(folder.join(file), crashed.join(file)).unwrap();
    }
    drop(desk);
    assert!(!folder.join("running").exists());
    assert!(open(&folder).unwrap().reopened().is_none());
    let desk = open(&crashed).unwrap();
    let said = desk.reopened().expect("told");
    assert!(
        said.contains("did not close properly") && said.contains("Nothing is known to be lost"),
        "{said}"
    );
    assert_eq!(desk.history().now, 3);
    drop(desk);
    let _ = std::fs::remove_dir_all(&folder);
    let _ = std::fs::remove_dir_all(&crashed);
}

#[test]
fn everything_can_be_put_back_to_before_claude_connected() {
    let folder = fresh("putback");
    let desk = open(&folder).unwrap();
    desk.edit(
        "Person",
        &[Command::RenameProject {
            name: "Mine".into(),
        }],
    )
    .unwrap();
    let connected = desk.now().step;
    let at = editor_desk::seconds_now() + 1;
    let before_claude = desk.now().project;
    for i in 0..3 {
        let mut draft = desk.draft();
        editor_core::apply(
            &mut draft.project,
            &draft.library,
            editor_core::apply::By::CLAUDE,
            &Command::NewTimeline {
                name: format!("Claude {i}"),
                shape: None,
            },
        )
        .unwrap();
        desk.commit(draft, "Claude's script", Made::default())
            .unwrap();
    }
    assert_eq!(desk.steps_since(connected), (3, 0));
    assert_eq!(desk.step_before(at), desk.now().step, "by time too");
    desk.put_back_to(connected, false).unwrap();
    // Names are never given out twice, so the counter stays where it got to.
    assert_eq!(
        Project {
            next_id: before_claude.next_id,
            ..desk.now().project.as_ref().clone()
        },
        *before_claude
    );
    // And back again, because it is only a step in the history.
    desk.redo().unwrap();
    assert_eq!(desk.now().project.timelines.len(), 2);
    desk.put_back_to(connected, false).unwrap();
    desk.edit(
        "Person again",
        &[Command::RenameProject {
            name: "Later".into(),
        }],
    )
    .unwrap();
    // The person's own later change goes too, so it has to be asked for.
    let err = desk.put_back_to(connected, false).unwrap_err();
    assert_eq!(err.code, "has_your_changes");
    desk.put_back_to(connected, true).unwrap();
    assert_eq!(desk.now().project.name, "Mine");
    assert_eq!(
        desk.put_back_to(connected, true).unwrap_err().code,
        "nothing_to_undo"
    );
    assert_eq!(
        desk.put_back_to(9999, true).unwrap_err().code,
        "no_such_step"
    );
    drop(desk);
    let again = open(&folder).unwrap();
    assert_eq!(again.now().project.name, "Mine");
    drop(again);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn bin_entries_over_thirty_days_old_go_and_newer_ones_stay() {
    let folder = fresh("bin");
    let desk = open(&folder).unwrap();
    for name in ["old", "new"] {
        desk.edit(
            "New edit",
            &[Command::NewTimeline {
                name: name.into(),
                shape: None,
            }],
        )
        .unwrap();
    }
    let ids: Vec<TimelineId> = desk
        .now()
        .project
        .timelines
        .iter()
        .skip(1)
        .map(|t| t.id)
        .collect();
    desk.edit_with("Delete", |draft| {
        for (id, age_days) in ids.iter().zip([40u64, 5]) {
            let gone = draft.project.timeline(*id).unwrap().clone();
            let time = editor_desk::seconds_now() - age_days * 24 * 3600;
            draft.project.timelines.retain(|t| t.id != *id);
            draft.project.bin.push(Binned {
                timeline: gone,
                by: Author::Claude,
                time,
            });
        }
        Ok(Made::default())
    })
    .unwrap();
    assert_eq!(desk.now().project.bin.len(), 2);
    drop(desk);
    let again = open(&folder).unwrap();
    let bin = &again.now().project.bin;
    assert_eq!(bin.len(), 1);
    assert_eq!(bin[0].timeline.name, "new");
    // It was a step, so even that can be undone.
    again.undo().unwrap();
    assert_eq!(again.now().project.bin.len(), 2);
    drop(again);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn taking_back_a_new_edit_and_redoing_it_brings_its_contents_back() {
    let folder = fresh("redo-timeline");
    let desk = open(&folder).unwrap();
    desk.edit("Media", &[Command::AddMedia { media: video() }])
        .unwrap();
    let media = desk.now().project.media[0].id;
    // Claude makes a new edit with two moments in it, as one step.
    let mut draft = desk.draft();
    let library = draft.library.clone();
    let claude = editor_core::apply::By::CLAUDE;
    let made = editor_core::apply(
        &mut draft.project,
        &library,
        claude,
        &Command::NewTimeline {
            name: "Best of".into(),
            shape: Some(Shape::Tall),
        },
    )
    .unwrap();
    let timeline = made.timelines[0];
    let pieces = [(10.0, 20.0), (50.0, 60.0)]
        .iter()
        .map(|(a, b)| NewPiece {
            source: Source::Media(media),
            span: Span {
                from: Ticks::from_seconds(*a),
                to: Ticks::from_seconds(*b),
            },
        })
        .collect();
    editor_core::apply(
        &mut draft.project,
        &library,
        claude,
        &Command::Insert {
            timeline,
            pieces,
            at: InsertAt::End,
            slice: None,
        },
    )
    .unwrap();
    desk.commit(draft, "Make Best of", Made::default()).unwrap();
    let made_state = desk.now().project;
    let rows = desk.review();
    let row = rows
        .iter()
        .find(|r| r.kind == editor_core::review::RowKind::NewTimeline)
        .expect("a row for the new edit");
    assert!(!row.undone);

    desk.undo_change(row.id).unwrap();
    assert_eq!(desk.now().project.timelines.len(), 1);
    let rows = desk.review();
    let row = rows
        .iter()
        .find(|r| r.kind == editor_core::review::RowKind::NewTimeline)
        .expect("the row stays, as taken back");
    assert!(row.undone);

    desk.redo_change(row.id).unwrap();
    let now = desk.now().project;
    let best = now.timeline(timeline).expect("the edit is back");
    assert_eq!(best.main.len(), 2, "with what was in it");
    assert_eq!(best, made_state.timeline(timeline).unwrap());
    assert_eq!(
        desk.history()
            .steps
            .iter()
            .filter(|s| s.title == UNDO_ONE || s.title == REDO_ONE)
            .count(),
        2
    );
    // Taking back the only other edit is not allowed to leave nothing.
    drop(desk);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn one_cut_among_a_thousand_clips_is_quick() {
    let folder = fresh("speed");
    let desk = open(&folder).unwrap();
    desk.edit("Media", &[Command::AddMedia { media: video() }])
        .unwrap();
    let media = desk.now().project.media[0].id;
    let pieces: Vec<NewPiece> = (0..1000)
        .map(|i| NewPiece {
            source: Source::Media(media),
            span: Span {
                from: Ticks::from_seconds(i as f64 * 0.5),
                to: Ticks::from_seconds(i as f64 * 0.5 + 0.4),
            },
        })
        .collect();
    desk.edit(
        "Insert",
        &[Command::Insert {
            timeline: TimelineId(1),
            pieces,
            at: InsertAt::End,
            slice: None,
        }],
    )
    .unwrap();
    assert_eq!(desk.now().project.timelines[0].main.len(), 1000);
    let mut times = Vec::new();
    for i in 0..60 {
        let t = desk.now().project.timelines[0].clone();
        let clip = t
            .main
            .iter()
            .filter(|c| c.is_live() && c.length.0 >= 10)
            .nth(500 + i % 7)
            .unwrap();
        let from = Ticks(clip.start.0 + Ticks::from_seconds(0.1).0);
        let command = Command::Cut {
            clip: clip.id,
            spans: vec![Span {
                from,
                to: Ticks(from.0 + Ticks::from_seconds(0.1).0),
            }],
            why: "speed".into(),
        };
        let start = std::time::Instant::now();
        desk.edit("Cut", &[command]).unwrap();
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(f64::total_cmp);
    let median = times[times.len() / 2];
    println!(
        "one cut among 1,000 clips: median {median:.3} ms, slowest {:.3} ms",
        times[times.len() - 1]
    );
    let limit = if cfg!(debug_assertions) { 40.0 } else { 2.0 };
    assert!(median < limit, "median {median} ms");
    let _ = desk.wait_until_saved();
    drop(desk);
    let _ = std::fs::remove_dir_all(&folder);
    let _unused: Option<Arc<()>> = None;
}

/// A page that crashes mid-drag never says the drag is over, so the flag has to run out by itself.
#[test]
fn a_forgotten_drag_expires() {
    let folder = fresh("drag");
    let desk = open(&folder).expect("opens");
    desk.set_dragging(true);
    assert!(
        !desk.wait_for_hand(std::time::Duration::from_millis(200)),
        "still dragging at first"
    );
    assert!(
        desk.wait_for_hand(std::time::Duration::from_secs(15)),
        "the drag should have expired"
    );
    desk.set_dragging(true);
    desk.set_dragging(false);
    assert!(desk.wait_for_hand(std::time::Duration::from_millis(50)));
    let _ = std::fs::remove_dir_all(&folder);
}
