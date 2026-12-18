//! The rows of the Changes tab: what Claude did, one row for each thing, and what clears them.

mod common;

use common::*;
use editor_core::apply::By;
use editor_core::change::{Step, compare};
use editor_core::review::{ReviewRow, RowKind, rows};
use editor_core::*;

/// Runs commands as one step by someone, and keeps the step like the desk does.
struct Log {
    project: Project,
    library: Library,
    steps: Vec<Step>,
}

impl Log {
    fn new(project: Project, library: Library) -> Log {
        Log {
            project,
            library,
            steps: Vec::new(),
        }
    }

    fn step(&mut self, by: Author, commands: Vec<Command>) -> Made {
        let mut draft = self.project.clone();
        let who = if by == Author::Claude {
            By::CLAUDE
        } else {
            By::PERSON
        };
        let mut made = Made::default();
        for command in &commands {
            let one = apply(&mut draft, &self.library, who, command)
                .unwrap_or_else(|e| panic!("{command:?}: {e}"));
            made.clips.extend(one.clips);
            made.items.extend(one.items);
        }
        let changes = compare(&self.project, &draft);
        let number = self.steps.len() as u64 + 1;
        self.steps.push(Step {
            number,
            on_top_of: number - 1,
            by,
            title: "test".into(),
            time: 0,
            changes,
            next_id: draft.next_id,
        });
        self.project = draft;
        made
    }

    fn rows(&self) -> Vec<ReviewRow> {
        rows(&self.project, &self.library, &self.steps)
    }
}

fn titles(rows: &[ReviewRow]) -> Vec<String> {
    rows.iter().map(|r| r.title.clone()).collect()
}

fn log() -> (Log, MediaId) {
    let (mut project, media) = with_stream(120.0, 360);
    let library = library_with(
        media,
        talk(&[
            (10.0, 14.0, "the alarm goes off right now."),
            (16.0, 20.0, "we are fine, we are fine."),
            (30.0, 34.0, "so the alarm goes off again."),
            (40.0, 44.0, "and that was the end of it."),
        ]),
    );
    let clip = project.timelines[0].main[0].id;
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::Delete {
            clips: vec![clip],
            leave_gap: false,
            why: String::new(),
        },
    );
    (Log::new(project, library), media)
}

fn pieces(media: MediaId, spans: &[(f64, f64)]) -> Vec<NewPiece> {
    spans
        .iter()
        .map(|(a, b)| NewPiece {
            source: Source::Media(media),
            span: span(*a, *b),
        })
        .collect()
}

#[test]
fn added_moved_sped_up_and_reframed_clips_each_get_a_row() {
    let (mut log, media) = log();
    let made = log.step(
        Author::Claude,
        vec![Command::Insert {
            timeline: TimelineId(1),
            pieces: pieces(media, &[(9.8, 14.2), (15.8, 20.2), (29.8, 34.2)]),
            at: InsertAt::End,
            slice: None,
        }],
    );
    let rows = log.rows();
    assert_eq!(
        rows.iter().filter(|r| r.kind == RowKind::Added).count(),
        3,
        "{:?}",
        titles(&rows)
    );
    assert!(
        rows[0].title.starts_with("Added stream.mp4 at 0:09"),
        "{}",
        rows[0].title
    );
    assert!(rows[0].words.starts_with("the alarm"), "{}", rows[0].words);

    let ids = made.clips;
    log.step(
        Author::Claude,
        vec![Command::Move {
            clips: vec![ids[2]],
            after: None,
        }],
    );
    log.step(
        Author::Claude,
        vec![Command::ChangeClips {
            clips: vec![ids[0]],
            to: ClipChange {
                speed_percent: Some(150),
                ..Default::default()
            },
        }],
    );
    log.step(
        Author::Claude,
        vec![Command::ChangeClips {
            clips: vec![ids[1]],
            to: ClipChange {
                framing: Some(Framing {
                    scale: 1.3,
                    x: 0.5,
                    y: 0.4,
                }),
                ..Default::default()
            },
        }],
    );
    let rows = log.rows();
    let all = titles(&rows);
    assert!(
        all.iter().any(|t| t.starts_with("Moved stream.mp4")),
        "{all:?}"
    );
    assert!(all.iter().any(|t| t == "Sped up to 150%"), "{all:?}");
    assert!(all.iter().any(|t| t == "Reframed, 1.3x"), "{all:?}");
    assert_eq!(rows.iter().filter(|r| r.kind == RowKind::Added).count(), 3);
}

#[test]
fn splitting_and_cutting_give_one_row_for_the_cut_and_none_for_the_pieces() {
    let (mut log, media) = log();
    let made = log.step(
        Author::Person,
        vec![Command::Insert {
            timeline: TimelineId(1),
            pieces: pieces(media, &[(0.0, 60.0)]),
            at: InsertAt::End,
            slice: None,
        }],
    );
    log.step(
        Author::Claude,
        vec![Command::Cut {
            clip: made.clips[0],
            spans: vec![span(20.0, 25.0)],
            why: "dead air".into(),
        }],
    );
    let rows = log.rows();
    assert_eq!(rows.len(), 1, "{:?}", titles(&rows));
    assert_eq!(rows[0].kind, RowKind::Cut);
    assert_eq!(rows[0].title, "Cut 5.0 s, dead air");
    assert_eq!(rows[0].at, Frames(600));
}

#[test]
fn a_cut_says_what_went_with_it_and_what_may_be_wrong() {
    let (mut log, media) = log();
    let made = log.step(
        Author::Person,
        vec![Command::Insert {
            timeline: TimelineId(1),
            pieces: pieces(media, &[(0.0, 60.0)]),
            at: InsertAt::End,
            slice: None,
        }],
    );
    let clip = made.clips[0];
    let what = What::Text {
        text: "Wait".into(),
        look: TextLook::default(),
        place: Place::default(),
        enter: Motion::default(),
        leave: Motion::default(),
    };
    let item = Item {
        id: ItemId(0),
        lane: LaneKind::Text,
        row: 0,
        start: Anchor::Moment {
            clip,
            at: seconds(31.0),
        },
        end: End::After(Frames(60)),
        what,
        by_hand: vec![],
        inside: None,
    };
    log.step(
        Author::Person,
        vec![Command::AddItem {
            timeline: TimelineId(1),
            item,
        }],
    );
    // Cut from the middle of the sentence "so the alarm goes off again." (30 to 34 s), taking the text with it.
    log.step(
        Author::Claude,
        vec![Command::Cut {
            clip,
            spans: vec![span(30.5, 33.0)],
            why: "trim".into(),
        }],
    );
    let rows = log.rows();
    assert_eq!(rows.len(), 1, "{:?}", titles(&rows));
    assert_eq!(rows[0].also.as_deref(), Some("Also hides text \"Wait\""));
    assert!(
        rows[0]
            .warning
            .as_deref()
            .is_some_and(|w| w.contains("sentence") || w.contains("word")),
        "{:?}",
        rows[0].warning
    );
}

#[test]
fn what_the_person_changes_afterwards_is_no_longer_claudes() {
    let (mut log, media) = log();
    let made = log.step(
        Author::Claude,
        vec![Command::Insert {
            timeline: TimelineId(1),
            pieces: pieces(media, &[(9.8, 14.2), (15.8, 20.2)]),
            at: InsertAt::End,
            slice: None,
        }],
    );
    log.step(
        Author::Claude,
        vec![Command::ChangeClips {
            clips: vec![made.clips[0]],
            to: ClipChange {
                speed_percent: Some(150),
                ..Default::default()
            },
        }],
    );
    assert_eq!(log.rows().len(), 3);
    // The person sets the volume of the first clip: its rows go, the other clip's stays.
    log.step(
        Author::Person,
        vec![Command::ChangeClips {
            clips: vec![made.clips[0]],
            to: ClipChange {
                volume: Some(50),
                ..Default::default()
            },
        }],
    );
    let rows = log.rows();
    assert_eq!(rows.len(), 1, "{:?}", titles(&rows));
    assert_eq!(rows[0].clip, Some(made.clips[1]));
}

#[test]
fn a_new_edit_has_a_row_and_a_removed_one_too() {
    let (mut log, _) = log();
    log.step(
        Author::Claude,
        vec![Command::NewTimeline {
            name: "Best of".into(),
            shape: Some(Shape::Tall),
        }],
    );
    let rows = log.rows();
    assert_eq!(rows[0].kind, RowKind::NewTimeline);
    assert_eq!(rows[0].title, "New edit: Best of");
    log.step(
        Author::Claude,
        vec![Command::DeleteTimeline {
            timeline: rows[0].timeline,
        }],
    );
    let rows = log.rows();
    assert!(
        rows.iter().any(|r| r.kind == RowKind::Removed
            && r.title.contains("Best of")
            && r.title.contains("bin")),
        "{:?}",
        titles(&rows)
    );
}

#[test]
fn moved_names_only_the_clips_that_changed_places() {
    use editor_core::review::moved;
    let ids: Vec<ClipId> = (1..=6).map(ClipId).collect();
    let mut after = ids.clone();
    let c4 = after.remove(3);
    after.insert(0, c4);
    assert_eq!(moved(&ids, &after), vec![ClipId(4)]);
    assert!(moved(&ids, &ids).is_empty());
    // New clips are not "moved".
    let mut with_new = ids.clone();
    with_new.insert(2, ClipId(99));
    assert!(moved(&ids, &with_new).is_empty());
}
