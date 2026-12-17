//! Slices in the desk: Claude's changes of slices have rows that can be taken back one by one, and so
//! has a change that only renamed something.

use std::path::PathBuf;

use editor_core::apply::By;
use editor_core::review::RowKind;
use editor_core::*;
use editor_desk::Desk;

fn fresh(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("editor-desk-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

fn open(name: &str) -> (Desk, MediaId) {
    let desk = Desk::open(&fresh(name), "Test", tokio::sync::broadcast::channel(100).0).unwrap();
    let media = Media {
        id: MediaId(0),
        name: "stream.mp4".into(),
        path: "stream.mp4".into(),
        fingerprint: "s".into(),
        kind: MediaKind::Video {
            length: Ticks::from_seconds(600.0),
            rate: Rate::THIRTY,
            width: 640,
            height: 360,
            has_sound: true,
        },
        word_fixes: vec![],
    };
    let made = desk
        .edit("Add", &[Command::AddMedia { media }])
        .unwrap()
        .made;
    (desk, made.media[0])
}

/// What a script by Claude does: a copy, the commands, and one step.
fn by_claude(desk: &Desk, title: &str, commands: &[Command]) -> Made {
    let mut draft = desk.draft();
    let mut made = Made::default();
    for command in commands {
        let one = apply(&mut draft.project, &draft.library, By::CLAUDE, command).unwrap();
        editor_desk::add(&mut made, one);
    }
    desk.commit(draft, title, made.clone()).unwrap();
    made
}

fn state(desk: &Desk) -> Vec<(Option<SliceId>, bool)> {
    let now = desk.now();
    let t = &now.project.timelines[0];
    t.main.iter().map(|c| (c.slice, c.is_live())).collect()
}

#[test]
fn dropping_a_slice_can_be_taken_back_and_done_again_from_its_row() {
    let (desk, media) = open("slice-rows");
    let made = by_claude(
        &desk,
        "List",
        &[Command::AddSlices {
            timeline: TimelineId(1),
            slices: vec![Slice {
                id: SliceId(0),
                name: "the alarm".into(),
                why: "w".into(),
                source: None,
                state: SliceState::Kept,
                by_hand: vec![],
            }],
        }],
    );
    let slice = made.slices[0];
    by_claude(
        &desk,
        "Add",
        &[Command::Insert {
            timeline: TimelineId(1),
            pieces: vec![NewPiece {
                source: Source::Media(media),
                span: Span {
                    from: Ticks::from_seconds(10.0),
                    to: Ticks::from_seconds(20.0),
                },
            }],
            at: InsertAt::End,
            slice: Some(slice),
        }],
    );
    by_claude(
        &desk,
        "Drop",
        &[Command::ChangeSlice {
            slice,
            to: SliceChange {
                state: Some(SliceState::Dropped),
                ..Default::default()
            },
        }],
    );
    assert_eq!(state(&desk), vec![(Some(slice), false)]);
    let row = desk
        .review()
        .into_iter()
        .find(|r| r.kind == RowKind::Removed)
        .expect("a row for the drop");
    assert_eq!(row.title, "Dropped \"the alarm\"");

    // Taking it back brings the clip back too, not only the word on the slice.
    desk.undo_change(row.id).unwrap();
    assert_eq!(state(&desk), vec![(Some(slice), true)]);
    assert_eq!(
        desk.now().project.timelines[0].slice(slice).unwrap().state,
        SliceState::Draft
    );
    let row = desk
        .review()
        .into_iter()
        .find(|r| r.kind == RowKind::Removed)
        .unwrap();
    assert!(row.undone);
    desk.redo_change(row.id).unwrap();
    assert_eq!(state(&desk), vec![(Some(slice), false)]);
    assert_eq!(
        desk.now().project.timelines[0].slice(slice).unwrap().state,
        SliceState::Dropped
    );
}

#[test]
fn a_change_that_only_renamed_the_project_can_be_undone_in_one_click() {
    let (desk, _) = open("rename-row");
    desk.keep_all();
    by_claude(
        &desk,
        "Rename",
        &[Command::RenameProject {
            name: "Nuggets".into(),
        }],
    );
    let rows = desk.review();
    assert_eq!(rows.len(), 1, "{rows:?}");
    desk.undo_change(rows[0].id).unwrap();
    assert_eq!(desk.now().project.name, "Test");
    let rows = desk.review();
    assert!(rows[0].undone);
    desk.redo_change(rows[0].id).unwrap();
    assert_eq!(desk.now().project.name, "Nuggets");
}

fn idea(name: &str) -> Slice {
    Slice {
        id: SliceId(0),
        name: name.into(),
        why: "w".into(),
        source: None,
        state: SliceState::Idea,
        by_hand: vec![],
    }
}

fn keep(slice: SliceId) -> Command {
    Command::ChangeSlice {
        slice,
        to: SliceChange {
            state: Some(SliceState::Kept),
            ..Default::default()
        },
    }
}

#[test]
fn taking_back_the_list_out_of_order_keeps_what_was_done_since() {
    let (desk, media) = open("list-out-of-order");
    let listed = by_claude(
        &desk,
        "List",
        &[Command::AddSlices {
            timeline: TimelineId(1),
            slices: vec![idea("one"), idea("two")],
        }],
    )
    .slices;
    let (one, two) = (listed[0], listed[1]);
    let listed_row = || {
        desk.review()
            .into_iter()
            .find(|r| r.title.starts_with("Listed"))
            .expect("the row of the list")
    };
    // Kept later: the row of the list is not taken back by that.
    by_claude(&desk, "Keep", &[keep(one), keep(two)]);
    assert!(!listed_row().undone, "{:?}", listed_row());

    // One has footage: taking the list back is refused, and nothing changes.
    by_claude(
        &desk,
        "Add",
        &[Command::Insert {
            timeline: TimelineId(1),
            pieces: vec![NewPiece {
                source: Source::Media(media),
                span: Span {
                    from: Ticks::from_seconds(10.0),
                    to: Ticks::from_seconds(20.0),
                },
            }],
            at: InsertAt::End,
            slice: Some(one),
        }],
    );
    let before = desk.now().project.timelines[0].slices.clone();
    let refused = desk.undo_change(listed_row().id).unwrap_err();
    assert_eq!(refused.code, "slice_has_clips");
    assert_eq!(desk.now().project.timelines[0].slices, before);

    // A later change taken back alone leaves the others as they are now.
    let kept_row = desk
        .review()
        .into_iter()
        .find(|r| r.title.starts_with("Kept"))
        .expect("the row of keeping");
    desk.undo_change(kept_row.id).unwrap();
    let t = &desk.now().project.timelines[0];
    assert_eq!(
        t.slice(one).unwrap().state,
        SliceState::Draft,
        "has footage"
    );
    assert_eq!(t.slice(two).unwrap().state, SliceState::Idea);
    assert_eq!(t.slices.len(), 2);
}
