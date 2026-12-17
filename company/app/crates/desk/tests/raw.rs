//! Raw footage in the desk: it is saved, it can be undone, and "What Claude changed" says where it
//! starts now.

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

fn open(folder: &std::path::Path) -> Desk {
    Desk::open(folder, "Test", tokio::sync::broadcast::channel(100).0).unwrap()
}

fn minutes(m: f64) -> Ticks {
    Ticks::from_seconds(m * 60.0)
}

fn stream(desk: &Desk) -> MediaId {
    let media = Media {
        id: MediaId(0),
        name: "stream.mp4".into(),
        path: "stream.mp4".into(),
        fingerprint: "s".into(),
        kind: MediaKind::Video {
            length: minutes(150.0),
            rate: Rate::THIRTY,
            width: 640,
            height: 360,
            has_sound: true,
        },
        word_fixes: vec![],
    };
    desk.edit("Add", &[Command::AddMedia { media }])
        .unwrap()
        .made
        .media[0]
}

fn by_claude(desk: &Desk, title: &str, command: Command) {
    let mut draft = desk.draft();
    let mut made = Made::default();
    let one = apply(&mut draft.project, &draft.library, By::CLAUDE, &command).unwrap();
    editor_desk::add(&mut made, one);
    desk.commit(draft, title, made).unwrap();
}

fn raw_from(desk: &Desk) -> Ticks {
    desk.now().project.timelines[0].raw[0].span.from
}

#[test]
fn moving_the_raw_footage_up_is_saved_undone_and_told_to_the_person() {
    let folder = fresh("raw");
    let desk = open(&folder);
    let media = stream(&desk);
    desk.edit(
        "Raw",
        &[Command::AddRaw {
            timeline: TimelineId(1),
            part: RawPart {
                media,
                span: Span {
                    from: Ticks::ZERO,
                    to: minutes(150.0),
                },
            },
        }],
    )
    .unwrap();
    desk.keep_all();
    by_claude(
        &desk,
        "Stretch",
        Command::UseRaw {
            timeline: TimelineId(1),
            to: minutes(30.0),
            media: Some(media),
        },
    );
    assert_eq!(raw_from(&desk), minutes(30.0));

    // The row says it, and one click takes it back.
    let rows = desk.review();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].kind, RowKind::Changed);
    assert_eq!(rows[0].title, "Raw footage now starts at 30:00");
    desk.undo_change(rows[0].id).unwrap();
    assert_eq!(raw_from(&desk), Ticks::ZERO);
    assert!(desk.review()[0].undone);
    desk.redo_change(desk.review()[0].id).unwrap();
    assert_eq!(raw_from(&desk), minutes(30.0));

    // A later stretch moves it on; the first row is not shown as taken back.
    by_claude(
        &desk,
        "Next",
        Command::UseRaw {
            timeline: TimelineId(1),
            to: minutes(60.0),
            media: Some(media),
        },
    );
    assert!(desk.review().iter().all(|r| !r.undone));

    // Saved: the project opens with it, and undo still works after that.
    desk.save_whole();
    let left = desk.now().project;
    drop(desk);
    let again = open(&folder);
    assert_eq!(again.now().project, left);
    assert_eq!(raw_from(&again), minutes(60.0));
    again.undo().unwrap();
    assert_eq!(raw_from(&again), minutes(30.0));
    drop(again);
    std::fs::remove_dir_all(&folder).unwrap();
}
