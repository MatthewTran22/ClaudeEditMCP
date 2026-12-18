//! Raw footage: the recording after the reel that nobody edited yet. See REEL.md.

mod common;

use common::*;
use editor_core::apply::By;
use editor_core::change::{compare, play, reversed};
use editor_core::*;

const T: TimelineId = TimelineId(1);

/// A project with an empty edit and a 2.5 hour stream that is all raw footage.
fn raw_stream() -> (Project, MediaId) {
    let mut project = Project::new("test");
    let library = Library::default();
    let media = run(
        &mut project,
        &library,
        By::PERSON,
        Command::AddMedia {
            media: video("stream.mp4", 9060.0, 720),
        },
    )
    .media[0];
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::AddRaw {
            timeline: T,
            part: RawPart {
                media,
                span: span(0.0, 9060.0),
            },
        },
    );
    (project, media)
}

fn add(project: &mut Project, name: &str, length: f64) -> MediaId {
    run(
        project,
        &Library::default(),
        By::PERSON,
        Command::AddMedia {
            media: video(name, length, 720),
        },
    )
    .media[0]
}

fn raw(project: &Project) -> Vec<RawPart> {
    project.timelines[0].raw.clone()
}

fn try_it(project: &mut Project, command: Command) -> Result<Made, Refused> {
    apply(project, &Library::default(), By::CLAUDE, &command)
}

#[test]
fn an_old_project_opens_without_raw_footage() {
    let (project, _) = raw_stream();
    let mut saved = serde_json::to_value(project.timelines[0].as_ref()).unwrap();
    saved.as_object_mut().unwrap().remove("raw");
    let old: Timeline = serde_json::from_value(saved).unwrap();
    assert!(old.raw.is_empty());
    let use_raw: Command = serde_json::from_str(r#"{"UseRaw":{"timeline":1,"to":0}}"#).unwrap();
    assert_eq!(
        use_raw,
        Command::UseRaw {
            timeline: T,
            to: Ticks::ZERO,
            media: None
        }
    );
}

#[test]
fn only_a_long_recording_on_an_empty_edit_goes_in_raw() {
    let empty = Timeline::new(T, "Edit 1");
    let long = video("a.mp4", 600.0, 720).kind;
    let short = video("b.mp4", 599.0, 720).kind;
    assert!(empty.takes_as_raw(&long));
    assert!(empty.takes_as_raw(&MediaKind::Sound {
        length: seconds(3600.0)
    }));
    assert!(!empty.takes_as_raw(&short));
    let picture = MediaKind::Image {
        width: 10,
        height: 10,
    };
    assert!(!empty.takes_as_raw(&picture));
    let (started, _) = with_stream(30.0, 720);
    assert!(!started.timelines[0].takes_as_raw(&long));
    let (with_raw, _) = raw_stream();
    assert!(!with_raw.timelines[0].takes_as_raw(&long));
}

#[test]
fn raw_footage_is_not_part_of_the_video() {
    let (project, _) = raw_stream();
    assert_eq!(length(&project), Frames::ZERO);
    assert_eq!(project.timelines[0].raw_left(), seconds(9060.0));
}

#[test]
fn raw_footage_must_be_inside_a_recording() {
    let (mut project, media) = raw_stream();
    let outside = try_it(
        &mut project,
        Command::AddRaw {
            timeline: T,
            part: RawPart {
                media,
                span: span(9000.0, 9100.0),
            },
        },
    );
    assert_eq!(outside.unwrap_err().code, "outside_file");
    assert_eq!(
        try_it(
            &mut project,
            Command::UseRaw {
                timeline: T,
                to: seconds(-1.0),
                media: None
            }
        )
        .unwrap_err()
        .code,
        "outside_file"
    );
    let (mut still, _) = with_stream(30.0, 720);
    assert_eq!(
        try_it(
            &mut still,
            Command::UseRaw {
                timeline: T,
                to: Ticks::ZERO,
                media: None
            }
        )
        .unwrap_err()
        .code,
        "no_raw"
    );
}

#[test]
fn using_raw_footage_moves_its_start_and_undo_brings_it_back() {
    let (mut project, _) = raw_stream();
    let before = project.clone();
    try_it(
        &mut project,
        Command::UseRaw {
            timeline: T,
            to: seconds(1800.0),
            media: None,
        },
    )
    .unwrap();
    assert_eq!(raw(&project)[0].span, span(1800.0, 9060.0));
    let changes = compare(&before, &project);
    let mut undone = project.clone();
    play(&mut undone, &reversed(&changes));
    assert_eq!(undone, before);

    // Going back does a stretch again.
    try_it(
        &mut project,
        Command::UseRaw {
            timeline: T,
            to: seconds(600.0),
            media: None,
        },
    )
    .unwrap();
    assert_eq!(raw(&project)[0].span, span(600.0, 9060.0));

    // Past the end uses it up, and it stays so that it can go back.
    try_it(
        &mut project,
        Command::UseRaw {
            timeline: T,
            to: seconds(9060.0),
            media: None,
        },
    )
    .unwrap();
    assert!(raw(&project)[0].is_used_up());
    assert_eq!(project.timelines[0].raw_left(), Ticks::ZERO);
    try_it(
        &mut project,
        Command::UseRaw {
            timeline: T,
            to: seconds(7000.0),
            media: None,
        },
    )
    .unwrap();
    assert_eq!(raw(&project)[0].span, span(7000.0, 9060.0));
}

#[test]
fn using_raw_footage_moves_the_part_being_worked_on() {
    let (mut project, first) = raw_stream();
    let second = add(&mut project, "second.mp4", 1200.0);
    try_it(
        &mut project,
        Command::AddRaw {
            timeline: T,
            part: RawPart {
                media: second,
                span: span(0.0, 1200.0),
            },
        },
    )
    .unwrap();
    try_it(
        &mut project,
        Command::UseRaw {
            timeline: T,
            to: seconds(60.0),
            media: Some(second),
        },
    )
    .unwrap();
    assert_eq!(raw(&project)[0].span, span(0.0, 9060.0));
    assert_eq!(raw(&project)[1].span, span(60.0, 1200.0));
    try_it(
        &mut project,
        Command::UseRaw {
            timeline: T,
            to: seconds(9060.0),
            media: None,
        },
    )
    .unwrap();
    try_it(
        &mut project,
        Command::UseRaw {
            timeline: T,
            to: seconds(120.0),
            media: None,
        },
    )
    .unwrap();
    assert!(raw(&project)[0].is_used_up(), "the first part is done");
    assert_eq!(raw(&project)[1].span, span(120.0, 1200.0));
    assert_eq!(raw(&project)[0].media, first);
}

#[test]
fn add_to_reel_puts_a_stretch_in_the_reel_and_moves_the_raw_footage_after_it() {
    let (mut project, media) = raw_stream();
    let stretch = span(2400.0, 2410.0);
    for command in add_to_reel(T, media, stretch, InsertAt::End, None) {
        try_it(&mut project, command).unwrap();
    }
    let t = &project.timelines[0];
    assert_eq!(t.main.len(), 1);
    assert_eq!(t.main[0].source, Source::Media(media));
    assert_eq!(t.main[0].start, stretch.from);
    assert_eq!(length(&project), Frames(300));
    // What was passed over stays in the recording; the raw footage starts after the stretch.
    assert_eq!(t.raw[0].span, span(2410.0, 9060.0));
}

#[test]
fn a_clip_becomes_raw_footage() {
    let (mut project, media) = with_stream(1200.0, 720);
    let clip = project.timelines[0].main[0].id;
    let before = project.clone();
    try_it(&mut project, Command::MakeRaw { clips: vec![clip] }).unwrap();
    let t = &project.timelines[0];
    assert!(t.main.is_empty());
    assert_eq!(
        t.raw,
        vec![RawPart {
            media,
            span: span(0.0, 1200.0)
        }]
    );
    let mut undone = project.clone();
    play(&mut undone, &reversed(&compare(&before, &project)));
    assert_eq!(undone, before);
}

#[test]
fn a_clip_with_things_tied_to_it_stays_in_the_reel() {
    let (mut project, _) = with_stream(1200.0, 720);
    let clip = project.timelines[0].main[0].id;
    let label = Item {
        id: ItemId(0),
        lane: LaneKind::Text,
        row: 0,
        start: Anchor::Moment {
            clip,
            at: seconds(5.0),
        },
        end: End::After(Frames(60)),
        what: What::Text {
            text: "hi".into(),
            look: TextLook::default(),
            place: Place::default(),
            enter: Motion::default(),
            leave: Motion::default(),
        },
        by_hand: vec![],
        inside: None,
    };
    try_it(
        &mut project,
        Command::AddItem {
            timeline: T,
            item: label,
        },
    )
    .unwrap();
    let refused = try_it(&mut project, Command::MakeRaw { clips: vec![clip] }).unwrap_err();
    assert_eq!(refused.code, "has_things_on_it");
}

#[test]
fn removing_a_file_counts_and_takes_its_raw_footage() {
    let (mut project, media) = raw_stream();
    let asked = apply(
        &mut project,
        &Library::default(),
        By::PERSON,
        &Command::RemoveMedia {
            media,
            with_clips: false,
        },
    );
    assert_eq!(asked.unwrap_err().code, "in_use");
    run(
        &mut project,
        &Library::default(),
        By::PERSON,
        Command::RemoveMedia {
            media,
            with_clips: true,
        },
    );
    assert!(raw(&project).is_empty());
}

fn undone(project: &Project, before: &Project) -> Project {
    let mut back = project.clone();
    play(&mut back, &reversed(&compare(before, project)));
    back
}

#[test]
fn raw_footage_can_be_taken_off_from_the_start_the_end_or_the_middle() {
    let (mut project, media) = raw_stream();
    let before = project.clone();
    let remove = |project: &mut Project, from: f64, to: f64| {
        try_it(
            project,
            Command::RemoveRaw {
                timeline: T,
                media,
                span: span(from, to),
            },
        )
    };
    // The middle splits the part; the recording and the reel are not touched.
    remove(&mut project, 1000.0, 2000.0).unwrap();
    assert_eq!(
        raw(&project),
        vec![
            RawPart {
                media,
                span: span(0.0, 1000.0)
            },
            RawPart {
                media,
                span: span(2000.0, 9060.0)
            }
        ]
    );
    assert_eq!(project.media, before.media);
    assert_eq!(length(&project), Frames::ZERO);
    // A stretch over both parts and the gap between them shortens each.
    remove(&mut project, 900.0, 2100.0).unwrap();
    assert_eq!(raw(&project)[0].span, span(0.0, 900.0));
    assert_eq!(raw(&project)[1].span, span(2100.0, 9060.0));
    // The start and the end, then a whole part.
    remove(&mut project, 0.0, 100.0).unwrap();
    remove(&mut project, 9000.0, 9060.0).unwrap();
    assert_eq!(raw(&project)[0].span, span(100.0, 900.0));
    assert_eq!(raw(&project)[1].span, span(2100.0, 9000.0));
    remove(&mut project, 0.0, 1000.0).unwrap();
    assert_eq!(raw(&project).len(), 1);
    // Nothing there is refused, and changes nothing.
    let same = project.clone();
    assert_eq!(
        remove(&mut project, 1000.0, 2000.0).unwrap_err().code,
        "no_raw_there"
    );
    assert_eq!(project, same);
}

#[test]
fn taking_raw_footage_off_is_one_step_that_can_be_undone() {
    let (mut project, media) = raw_stream();
    let before = project.clone();
    try_it(
        &mut project,
        Command::RemoveRaw {
            timeline: T,
            media,
            span: span(0.0, 9060.0),
        },
    )
    .unwrap();
    assert!(raw(&project).is_empty());
    assert_eq!(undone(&project, &before), before);
}
