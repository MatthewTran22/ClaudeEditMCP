//! How slices are stored (SLICES.md): clips of one slice stay together, edits hand the slice on, and
//! "Good means hands off" for Claude. Ends with random commands that must never break these rules.

mod common;

use std::collections::HashSet;

use common::*;
use editor_core::apply::{By, copy};
use editor_core::change::{Step, compare, play, reversed};
use editor_core::check::{WarningKind, check};
use editor_core::review::{RowKind, rows};
use editor_core::*;

const T: TimelineId = TimelineId(1);

fn idea(name: &str) -> Slice {
    Slice {
        id: SliceId(0),
        name: name.into(),
        why: "she orders 80 nuggets".into(),
        source: None,
        state: SliceState::Idea,
        by_hand: Vec::new(),
    }
}

fn sentences() -> Vec<(f64, f64, &'static str)> {
    vec![
        (10.0, 14.0, "the alarm goes off right now."),
        (16.0, 20.0, "we are fine, we are fine."),
        (30.0, 34.0, "so the alarm goes off again."),
        (40.0, 44.0, "and that was the end of it."),
        (50.0, 54.0, "nobody said a word."),
    ]
}

/// An empty edit and one 2 minute recording with speech.
fn setup() -> (Project, Library, MediaId) {
    let (mut project, media) = with_stream(120.0, 360);
    let library = library_with(media, talk(&sentences()));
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
    project.timelines[0] = std::sync::Arc::new(Timeline {
        main: Vec::new(),
        ..project.timelines[0].as_ref().clone()
    });
    (project, library, media)
}

/// Like the desk: the command is applied to a copy, and kept only if it worked.
fn go(project: &mut Project, library: &Library, by: By, command: Command) -> Result<Made, Refused> {
    let mut draft = project.clone();
    let made = apply(&mut draft, library, by, &command)?;
    *project = draft;
    Ok(made)
}

fn ok(project: &mut Project, library: &Library, by: By, command: Command) -> Made {
    go(project, library, by, command.clone()).unwrap_or_else(|e| panic!("{command:?}: {e}"))
}

fn code(result: Result<Made, Refused>) -> String {
    result.expect_err("should have been refused").code
}

fn add_slices(project: &mut Project, library: &Library, names: &[&str]) -> Vec<SliceId> {
    let slices = names.iter().map(|n| idea(n)).collect();
    ok(
        project,
        library,
        By::CLAUDE,
        Command::AddSlices {
            timeline: T,
            slices,
        },
    )
    .slices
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

fn footage(
    project: &mut Project,
    library: &Library,
    by: By,
    slice: SliceId,
    media: MediaId,
    spans: &[(f64, f64)],
) -> Vec<ClipId> {
    ok(
        project,
        library,
        by,
        Command::Insert {
            timeline: T,
            pieces: pieces(media, spans),
            at: InsertAt::End,
            slice: Some(slice),
        },
    )
    .clips
}

fn state_of(project: &Project, slice: SliceId) -> SliceState {
    project.timelines[0].slice(slice).unwrap().state
}

fn set_state(project: &mut Project, library: &Library, by: By, slice: SliceId, to: SliceState) {
    ok(
        project,
        library,
        by,
        Command::ChangeSlice {
            slice,
            to: SliceChange {
                state: Some(to),
                ..Default::default()
            },
        },
    );
}

fn main(project: &Project) -> &[Clip] {
    &project.timelines[0].main
}

fn slices_of_main(project: &Project) -> Vec<Option<SliceId>> {
    main(project).iter().map(|c| c.slice).collect()
}

fn zoom_on(clip: ClipId, at: f64) -> Command {
    Command::AddItem {
        timeline: T,
        item: Item {
            id: ItemId(0),
            lane: LaneKind::Effects,
            row: 0,
            start: Anchor::Moment {
                clip,
                at: seconds(at),
            },
            end: End::After(Frames(30)),
            what: What::Zoom {
                amount: 1.2,
                x: 0.5,
                y: 0.5,
                arrive: Frames(5),
                leave: Frames(5),
                ease: Ease::Soft,
            },
            by_hand: vec![],
            inside: None,
        },
    }
}

// ---- Storing slices ----

#[test]
fn new_slices_get_new_names_and_a_why_of_one_line() {
    let (mut project, library, _) = setup();
    let long = format!("a\nb  {}", "x".repeat(300));
    let made = ok(
        &mut project,
        &library,
        By::CLAUDE,
        Command::AddSlices {
            timeline: T,
            slices: vec![
                Slice {
                    why: long,
                    ..idea("one")
                },
                idea("two"),
            ],
        },
    );
    let t = &project.timelines[0];
    assert_eq!(made.slices.len(), 2);
    assert_ne!(made.slices[0], made.slices[1]);
    assert_eq!(
        t.slices.iter().map(|s| s.id).collect::<Vec<_>>(),
        made.slices
    );
    let why = &t.slices[0].why;
    assert_eq!(why.chars().count(), Slice::LONGEST_WHY);
    assert!(why.starts_with("a b x"), "{why}");

    // Claude cannot list something as good or as a draft: that needs footage and the person.
    let mut good = idea("three");
    good.state = SliceState::Good;
    assert_eq!(
        code(go(
            &mut project,
            &library,
            By::CLAUDE,
            Command::AddSlices {
                timeline: T,
                slices: vec![good]
            }
        )),
        "bad_state"
    );
    let mut empty = idea("   ");
    empty.state = SliceState::Kept;
    assert_eq!(
        code(go(
            &mut project,
            &library,
            By::CLAUDE,
            Command::AddSlices {
                timeline: T,
                slices: vec![empty]
            }
        )),
        "no_name"
    );
}

#[test]
fn footage_makes_a_slice_a_draft_and_goes_where_the_order_says() {
    let (mut project, library, media) = setup();
    let ids = add_slices(&mut project, &library, &["a", "b", "c"]);
    // The last one first: its clip is alone, so it is last in the list and on Main.
    let c = footage(
        &mut project,
        &library,
        By::CLAUDE,
        ids[2],
        media,
        &[(50.0, 54.0)],
    );
    let a = footage(
        &mut project,
        &library,
        By::CLAUDE,
        ids[0],
        media,
        &[(10.0, 14.0)],
    );
    let b = footage(
        &mut project,
        &library,
        By::CLAUDE,
        ids[1],
        media,
        &[(30.0, 34.0)],
    );
    let order: Vec<ClipId> = main(&project).iter().map(|c| c.id).collect();
    assert_eq!(order, vec![a[0], b[0], c[0]]);
    assert_eq!(state_of(&project, ids[0]), SliceState::Draft);

    // More footage goes at the end of its own clips, not at the end of Main.
    let more = footage(
        &mut project,
        &library,
        By::CLAUDE,
        ids[0],
        media,
        &[(16.0, 20.0)],
    );
    let order: Vec<ClipId> = main(&project).iter().map(|c| c.id).collect();
    assert_eq!(order, vec![a[0], more[0], b[0], c[0]]);
    // Not next to its own clips: refused.
    assert_eq!(
        code(go(
            &mut project,
            &library,
            By::CLAUDE,
            Command::Insert {
                timeline: T,
                pieces: pieces(media, &[(40.0, 44.0)]),
                at: InsertAt::After(c[0]),
                slice: Some(ids[0]),
            }
        )),
        "not_next_to_slice"
    );
    // And not into a slice that is dropped.
    set_state(
        &mut project,
        &library,
        By::PERSON,
        ids[1],
        SliceState::Dropped,
    );
    assert_eq!(
        code(go(
            &mut project,
            &library,
            By::CLAUDE,
            Command::Insert {
                timeline: T,
                pieces: pieces(media, &[(40.0, 44.0)]),
                at: InsertAt::End,
                slice: Some(ids[1]),
            }
        )),
        "dropped"
    );
}

#[test]
fn split_cut_freeze_and_pauses_hand_the_slice_on() {
    let (mut project, library, media) = setup();
    let id = add_slices(&mut project, &library, &["a"])[0];
    let clip = footage(
        &mut project,
        &library,
        By::PERSON,
        id,
        media,
        &[(9.8, 20.2)],
    )[0];
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::Split {
            clip,
            at: seconds(12.0),
        },
    );
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::Cut {
            clip,
            spans: vec![span(10.5, 11.0)],
            why: "x".into(),
        },
    );
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::Freeze {
            clip,
            at: seconds(10.2),
            length: Frames(15),
        },
    );
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::ShortenPauses {
            timeline: T,
            clips: vec![],
            strength: Strength::Strong,
        },
    );
    assert!(main(&project).len() > 5, "{}", main(&project).len());
    assert!(
        main(&project).iter().all(|c| c.slice == Some(id)),
        "{:?}",
        slices_of_main(&project)
    );
    let dead = main(&project).iter().find(|c| !c.is_live()).unwrap().id;
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::BringBack { clips: vec![dead] },
    );
    assert!(main(&project).iter().all(|c| c.slice == Some(id)));
    // A gap left by deleting stands in for the clip, so it is in the slice too.
    let first = main(&project)[0].id;
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::Delete {
            clips: vec![first],
            leave_gap: true,
            why: String::new(),
        },
    );
    assert!(main(&project).iter().all(|c| c.slice == Some(id)));
}

#[test]
fn clips_of_a_slice_stay_together() {
    let (mut project, library, media) = setup();
    let ids = add_slices(&mut project, &library, &["a", "b"]);
    let a = footage(
        &mut project,
        &library,
        By::PERSON,
        ids[0],
        media,
        &[(10.0, 14.0), (16.0, 20.0)],
    );
    let b = footage(
        &mut project,
        &library,
        By::PERSON,
        ids[1],
        media,
        &[(30.0, 34.0)],
    );
    // New footage in the middle of a slice joins it.
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::Insert {
            timeline: T,
            pieces: pieces(media, &[(40.0, 44.0)]),
            at: InsertAt::After(a[0]),
            slice: None,
        },
    );
    assert_eq!(
        slices_of_main(&project),
        vec![Some(ids[0]), Some(ids[0]), Some(ids[0]), Some(ids[1])]
    );
    // Moving one clip of a slice away from it would split it: refused, nothing changes.
    let before = project.clone();
    assert_eq!(
        code(go(
            &mut project,
            &library,
            By::PERSON,
            Command::Move {
                clips: vec![a[0]],
                after: Some(b[0])
            }
        )),
        "splits_slice"
    );
    assert_eq!(project, before);
    // Pasted clips keep their slice only next to it.
    let copied = copy(&project.timelines[0], &[b[0]], &[]);
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::Paste {
            timeline: T,
            at: Frames(0),
            what: copied.clone(),
        },
    );
    assert_eq!(
        main(&project)[0].slice,
        None,
        "copied to the start, far from b"
    );
    let end = lay_out(&project.timelines[0]).length;
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::Paste {
            timeline: T,
            at: end,
            what: copied,
        },
    );
    assert_eq!(main(&project).last().unwrap().slice, Some(ids[1]));
}

#[test]
fn dropping_switches_clips_off_and_keeping_again_brings_back_only_those() {
    let (mut project, library, media) = setup();
    let id = add_slices(&mut project, &library, &["a"])[0];
    let clip = footage(
        &mut project,
        &library,
        By::PERSON,
        id,
        media,
        &[(10.0, 20.0)],
    )[0];
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::Cut {
            clip,
            spans: vec![span(12.0, 13.0)],
            why: "earlier".into(),
        },
    );
    let length = lay_out(&project.timelines[0]).length;
    set_state(&mut project, &library, By::PERSON, id, SliceState::Dropped);
    let t = &project.timelines[0];
    assert_eq!(lay_out(t).length, Frames::ZERO);
    assert_eq!(lay_out(t).slice(t, id), None);
    assert!(t.main.iter().all(|c| !c.is_live()));
    // A clip of a dropped slice does not come back by itself.
    let one = t.main[0].id;
    assert_eq!(
        code(go(
            &mut project,
            &library,
            By::PERSON,
            Command::BringBack { clips: vec![one] }
        )),
        "dropped"
    );
    set_state(&mut project, &library, By::PERSON, id, SliceState::Kept);
    let t = &project.timelines[0];
    assert_eq!(lay_out(t).length, length, "the cut from before stays cut");
    assert_eq!(t.main.iter().filter(|c| !c.is_live()).count(), 1);
    assert_eq!(
        state_of(&project, id),
        SliceState::Draft,
        "it has footage again"
    );
    // Dropping one with nothing in it is only a word, and it can be kept as such.
    let empty = add_slices(&mut project, &library, &["empty"])[0];
    set_state(
        &mut project,
        &library,
        By::CLAUDE,
        empty,
        SliceState::Dropped,
    );
    set_state(&mut project, &library, By::CLAUDE, empty, SliceState::Kept);
    assert_eq!(state_of(&project, empty), SliceState::Kept);
    // Nothing to call good without footage.
    assert_eq!(
        code(go(
            &mut project,
            &library,
            By::PERSON,
            Command::ChangeSlice {
                slice: empty,
                to: SliceChange {
                    state: Some(SliceState::Good),
                    ..Default::default()
                }
            }
        )),
        "nothing_to_approve"
    );
}

#[test]
fn moving_a_slice_takes_its_clips_along_and_the_list_follows_main() {
    let (mut project, library, media) = setup();
    let ids = add_slices(&mut project, &library, &["a", "b", "c"]);
    for (id, spans) in [
        (ids[0], vec![(10.0, 14.0), (16.0, 20.0)]),
        (ids[1], vec![(30.0, 34.0)]),
        (ids[2], vec![(40.0, 44.0)]),
    ] {
        footage(&mut project, &library, By::PERSON, id, media, &spans);
    }
    ok(
        &mut project,
        &library,
        By::CLAUDE,
        Command::MoveSlice {
            slice: ids[2],
            after: None,
        },
    );
    let list = |p: &Project| {
        p.timelines[0]
            .slices
            .iter()
            .map(|s| s.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(list(&project), vec![ids[2], ids[0], ids[1]]);
    assert_eq!(
        slices_of_main(&project),
        vec![Some(ids[2]), Some(ids[0]), Some(ids[0]), Some(ids[1])]
    );
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::MoveSlice {
            slice: ids[2],
            after: Some(ids[0]),
        },
    );
    assert_eq!(list(&project), vec![ids[0], ids[2], ids[1]]);
    assert_eq!(
        slices_of_main(&project),
        vec![Some(ids[0]), Some(ids[0]), Some(ids[2]), Some(ids[1])]
    );
    // The person put it there: Claude leaves its place alone.
    let made = ok(
        &mut project,
        &library,
        By::CLAUDE,
        Command::MoveSlice {
            slice: ids[2],
            after: None,
        },
    );
    assert_eq!(made.left_alone.len(), 1);
    assert_eq!(list(&project), vec![ids[0], ids[2], ids[1]]);
    // Moving the clips of a whole slice with Move changes the list too.
    let all: Vec<ClipId> = main(&project)
        .iter()
        .filter(|c| c.slice == Some(ids[1]))
        .map(|c| c.id)
        .collect();
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::Move {
            clips: all,
            after: None,
        },
    );
    assert_eq!(list(&project), vec![ids[1], ids[0], ids[2]]);
}

#[test]
fn a_copied_edit_has_slices_with_names_of_their_own() {
    let (mut project, library, media) = setup();
    let id = add_slices(&mut project, &library, &["a"])[0];
    footage(
        &mut project,
        &library,
        By::PERSON,
        id,
        media,
        &[(10.0, 14.0)],
    );
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::CopyTimeline {
            timeline: T,
            name: "copy".into(),
        },
    );
    let copy = &project.timelines[1];
    let new = copy.slices[0].id;
    assert_ne!(new, id);
    assert_eq!(copy.main[0].slice, Some(new));
    assert_eq!(project.timeline_with_slice(id).unwrap().id, T);
    assert_eq!(project.timeline_with_slice(new).unwrap().id, copy.id);
}

// ---- Good means hands off ----

/// Slice a (three clips, a zoom on the first), slice b (one clip). a is good.
fn with_a_good_slice() -> (
    Project,
    Library,
    MediaId,
    Vec<SliceId>,
    Vec<ClipId>,
    Vec<ClipId>,
) {
    let (mut project, library, media) = setup();
    let ids = add_slices(&mut project, &library, &["the alarm", "the end"]);
    let a = footage(
        &mut project,
        &library,
        By::CLAUDE,
        ids[0],
        media,
        &[(9.8, 14.2), (15.8, 20.2), (29.8, 34.2)],
    );
    let b = footage(
        &mut project,
        &library,
        By::CLAUDE,
        ids[1],
        media,
        &[(39.8, 44.2)],
    );
    ok(&mut project, &library, By::CLAUDE, zoom_on(a[0], 10.0));
    set_state(&mut project, &library, By::CLAUDE, ids[0], SliceState::Good);
    (project, library, media, ids, a, b)
}

#[test]
fn claude_cannot_change_a_good_slice_in_any_way() {
    let (project, library, media, ids, a, b) = with_a_good_slice();
    let zoom = project.timelines[0].items[0].id;
    let mut item = project.timelines[0].items[0].clone();
    item.row = 1;
    let refused_for_claude = vec![
        Command::Split {
            clip: a[1],
            at: seconds(17.0),
        },
        Command::Cut {
            clip: a[1],
            spans: vec![span(16.0, 17.0)],
            why: "x".into(),
        },
        Command::Delete {
            clips: vec![a[1]],
            leave_gap: false,
            why: "x".into(),
        },
        Command::Trim {
            clip: a[1],
            edge: Edge::End,
            to: seconds(19.0),
        },
        Command::Freeze {
            clip: a[1],
            at: seconds(17.0),
            length: Frames(10),
        },
        Command::Move {
            clips: vec![a[2]],
            after: None,
        },
        Command::ChangeClips {
            clips: vec![a[1]],
            to: ClipChange {
                volume: Some(50),
                ..Default::default()
            },
        },
        // A fade in the middle of the slice is not a join.
        Command::ChangeClips {
            clips: vec![a[1]],
            to: ClipChange {
                fade_in: Some(Frames(5)),
                ..Default::default()
            },
        },
        // Nor is a fade on the first clip together with a change of sound.
        Command::ChangeClips {
            clips: vec![a[0]],
            to: ClipChange {
                fade_in: Some(Frames(5)),
                volume: Some(10),
                ..Default::default()
            },
        },
        Command::EditCaption {
            clip: a[0],
            edit: CaptionEdit::BreakBefore(WordKey(1000)),
        },
        Command::DetachSound { clip: a[1] },
        Command::Insert {
            timeline: T,
            pieces: pieces(media, &[(45.0, 46.0)]),
            at: InsertAt::End,
            slice: Some(ids[0]),
        },
        Command::Insert {
            timeline: T,
            pieces: pieces(media, &[(45.0, 46.0)]),
            at: InsertAt::After(a[0]),
            slice: None,
        },
        Command::CutStretch {
            timeline: T,
            from: Frames(0),
            to: Frames(100),
            leave_gap: true,
            why: "x".into(),
        },
        Command::ChangeSlice {
            slice: ids[0],
            to: SliceChange {
                name: Some("new".into()),
                ..Default::default()
            },
        },
        Command::ChangeSlice {
            slice: ids[0],
            to: SliceChange {
                state: Some(SliceState::Dropped),
                ..Default::default()
            },
        },
        Command::ChangeSlice {
            slice: ids[0],
            to: SliceChange {
                state: Some(SliceState::Kept),
                ..Default::default()
            },
        },
        // Things tied to its clips.
        zoom_on(a[2], 31.0),
        Command::ChangeItem { item },
        Command::RemoveItems { items: vec![zoom] },
        Command::DeleteTimeline { timeline: T },
        // A fixed word on the footage changes its captions.
        Command::FixWords {
            media,
            first: WordKey(1000),
            last: WordKey(1000),
            text: Some("Boom".into()),
        },
    ];
    for command in refused_for_claude {
        let mut p = project.clone();
        let result = go(&mut p, &library, By::CLAUDE, command.clone());
        let found = result.expect_err(&format!("{command:?} was allowed"));
        // The ones that fail for another plain reason would be fine too, but each of these is about the slice.
        assert!(
            found.code == "slice_is_good" || found.code == "splits_slice",
            "{command:?}: {found}"
        );
        assert_eq!(p, project, "{command:?} changed something");
    }
    let _ = b;
}

#[test]
fn the_joins_the_order_other_slices_and_the_whole_video_are_allowed() {
    let (mut project, library, media, ids, a, b) = with_a_good_slice();
    // Fades and early sound on its first and last clip.
    for (clip, to) in [
        (
            a[0],
            ClipChange {
                fade_in: Some(Frames(6)),
                sound_early: Some(Frames(4)),
                ..Default::default()
            },
        ),
        (
            a[2],
            ClipChange {
                fade_out: Some(Frames(6)),
                ..Default::default()
            },
        ),
    ] {
        ok(
            &mut project,
            &library,
            By::CLAUDE,
            Command::ChangeClips {
                clips: vec![clip],
                to,
            },
        );
    }
    // Its place in the order.
    ok(
        &mut project,
        &library,
        By::CLAUDE,
        Command::MoveSlice {
            slice: ids[0],
            after: Some(ids[1]),
        },
    );
    assert_eq!(slices_of_main(&project)[0], Some(ids[1]));
    // Anything in another slice, including the pause shortening of the whole edit, which leaves a good one alone.
    ok(
        &mut project,
        &library,
        By::CLAUDE,
        Command::Cut {
            clip: b[0],
            spans: vec![span(40.0, 41.0)],
            why: "x".into(),
        },
    );
    // Music for the whole video is tied to the timeline, not to a slice.
    ok(
        &mut project,
        &library,
        By::CLAUDE,
        Command::AddItem {
            timeline: T,
            item: Item {
                id: ItemId(0),
                lane: LaneKind::Effects,
                row: 0,
                start: Anchor::Timeline(Frames(0)),
                end: End::After(Frames(30)),
                what: What::Grey,
                by_hand: vec![],
                inside: None,
            },
        },
    );
    // A word fixed far from the footage.
    ok(
        &mut project,
        &library,
        By::CLAUDE,
        Command::FixWords {
            media,
            first: WordKey(9000),
            last: WordKey(9000),
            text: Some("x".into()),
        },
    );
    assert_eq!(state_of(&project, ids[0]), SliceState::Good);
}

#[test]
fn pauses_in_a_good_slice_are_not_shortened_by_claude() {
    let (mut project, library, media) = setup();
    let id = add_slices(&mut project, &library, &["a"])[0];
    let clip = footage(
        &mut project,
        &library,
        By::PERSON,
        id,
        media,
        &[(9.8, 20.2)],
    )[0];
    set_state(&mut project, &library, By::CLAUDE, id, SliceState::Draft);
    set_state(&mut project, &library, By::CLAUDE, id, SliceState::Good);
    for clips in [vec![], vec![clip]] {
        let mut p = project.clone();
        let command = Command::ShortenPauses {
            timeline: T,
            clips,
            strength: Strength::Strong,
        };
        assert_eq!(
            code(go(&mut p, &library, By::CLAUDE, command.clone())),
            "slice_is_good"
        );
        // The person may.
        ok(&mut p, &library, By::PERSON, command);
        assert!(main(&p).len() > 1);
    }
}

#[test]
fn the_person_may_change_a_good_slice_and_it_stays_good() {
    let (mut project, library, _, ids, a, _) = with_a_good_slice();
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::Split {
            clip: a[1],
            at: seconds(17.0),
        },
    );
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::ChangeClips {
            clips: vec![a[1]],
            to: ClipChange {
                volume: Some(50),
                ..Default::default()
            },
        },
    );
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::ChangeSlice {
            slice: ids[0],
            to: SliceChange {
                name: Some("renamed".into()),
                ..Default::default()
            },
        },
    );
    assert_eq!(state_of(&project, ids[0]), SliceState::Good);
    // And Claude does not rename what the person named.
    let made = ok(
        &mut project,
        &library,
        By::CLAUDE,
        Command::ChangeSlice {
            slice: ids[1],
            to: SliceChange {
                name: Some("x".into()),
                ..Default::default()
            },
        },
    );
    assert!(made.left_alone.is_empty());
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::ChangeSlice {
            slice: ids[1],
            to: SliceChange {
                name: Some("mine".into()),
                ..Default::default()
            },
        },
    );
    let made = ok(
        &mut project,
        &library,
        By::CLAUDE,
        Command::ChangeSlice {
            slice: ids[1],
            to: SliceChange {
                name: Some("again".into()),
                ..Default::default()
            },
        },
    );
    assert_eq!(made.left_alone.len(), 1);
    assert_eq!(project.timelines[0].slice(ids[1]).unwrap().name, "mine");
}

#[test]
fn opening_a_slice_again_lets_claude_in_and_the_message_says_how() {
    let (mut project, library, _, ids, a, _) = with_a_good_slice();
    let said = go(
        &mut project,
        &library,
        By::CLAUDE,
        Command::Split {
            clip: a[1],
            at: seconds(17.0),
        },
    )
    .unwrap_err();
    assert!(said.message.contains("open_again"), "{said}");
    assert!(said.message.contains("the alarm"), "{said}");
    assert!(said.message.contains(&format!("s{}", ids[0].0)), "{said}");
    set_state(
        &mut project,
        &library,
        By::CLAUDE,
        ids[0],
        SliceState::Draft,
    );
    assert_eq!(state_of(&project, ids[0]), SliceState::Draft);
    ok(
        &mut project,
        &library,
        By::CLAUDE,
        Command::Split {
            clip: a[1],
            at: seconds(17.0),
        },
    );
    // Good again, and hands off again.
    set_state(&mut project, &library, By::CLAUDE, ids[0], SliceState::Good);
    assert!(
        go(
            &mut project,
            &library,
            By::CLAUDE,
            Command::Split {
                clip: a[1],
                at: seconds(18.0)
            }
        )
        .is_err()
    );
}

// ---- Rows, undo and the two old bugs ----

/// Runs commands as steps, like the desk does, and keeps the steps.
struct Log {
    project: Project,
    library: Library,
    steps: Vec<Step>,
}

impl Log {
    fn step(&mut self, by: Author, commands: Vec<Command>) {
        let who = if by == Author::Claude {
            By::CLAUDE
        } else {
            By::PERSON
        };
        let mut draft = self.project.clone();
        for command in &commands {
            apply(&mut draft, &self.library, who, command)
                .unwrap_or_else(|e| panic!("{command:?}: {e}"));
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
    }

    fn titles(&self) -> Vec<String> {
        rows(&self.project, &self.library, &self.steps)
            .into_iter()
            .map(|r| r.title)
            .collect()
    }
}

fn log() -> (Log, MediaId) {
    let (project, library, media) = setup();
    (
        Log {
            project,
            library,
            steps: Vec::new(),
        },
        media,
    )
}

#[test]
fn slices_have_rows_and_dropping_is_one_row_not_a_row_for_each_clip() {
    let (mut log, media) = log();
    let list = vec![Command::AddSlices {
        timeline: T,
        slices: vec![idea("the alarm"), idea("the end"), idea("third")],
    }];
    log.step(Author::Claude, list);
    assert_eq!(log.titles(), vec!["Listed 3 moments"]);
    let ids: Vec<SliceId> = log.project.timelines[0]
        .slices
        .iter()
        .map(|s| s.id)
        .collect();
    log.step(
        Author::Claude,
        vec![Command::Insert {
            timeline: T,
            pieces: pieces(media, &[(10.0, 14.0), (16.0, 20.0)]),
            at: InsertAt::End,
            slice: Some(ids[0]),
        }],
    );
    let titles = log.titles();
    assert_eq!(titles.len(), 3, "{titles:?}");
    assert!(titles[1].starts_with("Added stream.mp4"), "{titles:?}");
    log.step(
        Author::Claude,
        vec![Command::ChangeSlice {
            slice: ids[0],
            to: SliceChange {
                state: Some(SliceState::Dropped),
                ..Default::default()
            },
        }],
    );
    let all = rows(&log.project, &log.library, &log.steps);
    let dropped: Vec<_> = all
        .iter()
        .filter(|r| r.title == "Dropped \"the alarm\"")
        .collect();
    assert_eq!(dropped.len(), 1, "{:?}", log.titles());
    assert_eq!(dropped[0].kind, RowKind::Removed);
    assert_eq!(dropped[0].slices, vec![ids[0]]);
    assert!(
        all.iter().all(|r| r.kind != RowKind::Cut),
        "{:?}",
        log.titles()
    );
    // What the person changes afterwards is no longer Claude's.
    log.step(
        Author::Person,
        vec![Command::ChangeSlice {
            slice: ids[0],
            to: SliceChange {
                state: Some(SliceState::Kept),
                ..Default::default()
            },
        }],
    );
    assert!(
        !log.titles().iter().any(|t| t.starts_with("Dropped")),
        "{:?}",
        log.titles()
    );
}

#[test]
fn a_change_that_only_renames_the_project_still_has_a_row_to_undo() {
    let (mut log, _) = log();
    log.step(
        Author::Claude,
        vec![Command::RenameProject {
            name: "Nuggets".into(),
        }],
    );
    assert_eq!(log.titles(), vec!["Renamed the project to \"Nuggets\""]);
    let (mut log, media) = self::log();
    log.step(
        Author::Claude,
        vec![Command::RenameMedia {
            media,
            name: "stream two".into(),
        }],
    );
    assert_eq!(
        log.titles(),
        vec!["Renamed the file \"stream.mp4\" to \"stream two\""]
    );
}

#[test]
fn the_first_added_row_is_there_when_new_pieces_follow_each_other() {
    let (mut log, media) = log();
    // The new edit is named from the project's counter.
    let new = TimelineId(log.project.next_id);
    log.step(
        Author::Claude,
        vec![
            Command::NewTimeline {
                name: "Best of".into(),
                shape: None,
            },
            Command::Insert {
                timeline: new,
                // The second starts where the first ends: not the halves of a split.
                pieces: pieces(media, &[(10.0, 14.0), (14.0, 20.0), (30.0, 34.0)]),
                at: InsertAt::End,
                slice: None,
            },
        ],
    );
    let titles = log.titles();
    assert_eq!(
        titles.iter().filter(|t| t.starts_with("Added")).count(),
        3,
        "{titles:?}"
    );
    assert!(
        titles.iter().any(|t| t.starts_with("New edit")),
        "{titles:?}"
    );
}

// ---- What check() must catch now ----

fn warnings(project: &Project, library: &Library) -> Vec<check::Warning> {
    let t = &project.timelines[0];
    check(project, library, t, &lay_out(t))
}

#[test]
fn the_first_and_last_line_of_a_slice_are_whole_sentences() {
    let (mut project, library, media) = setup();
    let ids = add_slices(&mut project, &library, &["the alarm", "the stray end"]);
    // Starts on "we are fine" in the middle of the sentence, and ends on a whole one.
    footage(
        &mut project,
        &library,
        By::PERSON,
        ids[0],
        media,
        &[(17.0, 20.3)],
    );
    // Ends on a lone "end of it." after "and that was the": cut off.
    footage(
        &mut project,
        &library,
        By::PERSON,
        ids[1],
        media,
        &[(39.8, 42.0)],
    );
    let found = warnings(&project, &library);
    let says = |needle: &str| {
        found
            .iter()
            .any(|w| w.kind == WarningKind::MidSentence && w.message.contains(needle))
    };
    assert!(says("\"the alarm\" (s"), "{found:#?}");
    assert!(says("starts in the middle of a sentence"), "{found:#?}");
    assert!(says("\"the stray end\" (s"), "{found:#?}");
    assert!(says("not the end of a sentence"), "{found:#?}");

    // A whole sentence at both ends: no complaint.
    let (mut project, library, media) = setup();
    let ids = add_slices(&mut project, &library, &["whole"]);
    footage(
        &mut project,
        &library,
        By::PERSON,
        ids[0],
        media,
        &[(9.8, 20.3)],
    );
    assert!(
        !warnings(&project, &library)
            .iter()
            .any(|w| w.kind == WarningKind::MidSentence),
        "{:#?}",
        warnings(&project, &library)
    );
}

#[test]
fn a_stray_word_after_a_finished_sentence_is_caught() {
    let (mut project, media) = with_stream(60.0, 360);
    let library = library_with(
        media,
        talk(&[(10.0, 14.0, "out of a stall again?"), (14.2, 14.8, "Chat.")]),
    );
    let t = &project.timelines[0];
    let clip = t.main[0].id;
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::Trim {
            clip,
            edge: Edge::Start,
            to: seconds(9.8),
        },
    );
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::Trim {
            clip,
            edge: Edge::End,
            to: seconds(15.0),
        },
    );
    let found = warnings(&project, &library);
    assert!(
        found.iter().any(|w| w.message.contains("stray \"Chat.\"")),
        "{found:#?}"
    );
}

#[test]
fn a_short_closing_line_is_not_stray_and_a_good_slice_is_not_warned_about() {
    let (mut project, media) = with_stream(60.0, 360);
    let library = library_with(
        media,
        talk(&[
            (10.0, 14.0, "Sorry, I just opened the window."),
            (14.2, 14.8, "No refunds."),
            (20.0, 24.0, "out of a stall again?"),
            (24.2, 24.8, "Chat."),
        ]),
    );
    let clip = project.timelines[0].main[0].id;
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::Delete {
            clips: vec![clip],
            leave_gap: false,
            why: String::new(),
        },
    );
    let ids = add_slices(&mut project, &library, &["no refunds", "chat"]);
    footage(
        &mut project,
        &library,
        By::PERSON,
        ids[0],
        media,
        &[(9.8, 15.0)],
    );
    footage(
        &mut project,
        &library,
        By::PERSON,
        ids[1],
        media,
        &[(19.8, 25.0)],
    );
    let stray = |project: &Project| -> Vec<String> {
        warnings(project, &library)
            .into_iter()
            .filter(|w| w.message.contains("stray"))
            .map(|w| w.message)
            .collect()
    };
    let found = stray(&project);
    assert!(
        !found.iter().any(|m| m.contains("No refunds")),
        "{found:#?}"
    );
    assert!(found.iter().any(|m| m.contains("\"Chat.\"")), "{found:#?}");

    // The person said good: its ends are theirs, and the warning goes, also for the whole video.
    set_state(&mut project, &library, By::PERSON, ids[1], SliceState::Good);
    assert!(stray(&project).is_empty(), "{:#?}", stray(&project));
}

#[test]
fn footage_for_the_first_slice_goes_after_clips_from_before_slices() {
    // The recording is one loose clip on Main, from before there were slices.
    let (mut project, media) = with_stream(120.0, 360);
    let library = library_with(media, talk(&sentences()));
    let loose = main(&project)[0].id;
    let ids = add_slices(&mut project, &library, &["the alarm"]);
    let made = footage(
        &mut project,
        &library,
        By::CLAUDE,
        ids[0],
        media,
        &[(10.0, 14.0)],
    );
    let order: Vec<ClipId> = main(&project).iter().map(|c| c.id).collect();
    assert_eq!(order, vec![loose, made[0]]);
}

#[test]
fn a_reframe_or_zoom_that_cuts_words_printed_on_the_picture_warns() {
    let (mut project, mut library, media) = setup();
    library.facts.insert(
        media,
        Facts {
            words_on_picture: Some(true),
            ..Default::default()
        },
    );
    let ids = add_slices(&mut project, &library, &["the alarm"]);
    let clip = footage(
        &mut project,
        &library,
        By::PERSON,
        ids[0],
        media,
        &[(9.8, 20.3)],
    )[0];
    let cuts = |p: &Project| {
        warnings(p, &library)
            .into_iter()
            .filter(|w| w.message.contains("words printed on the picture"))
            .collect::<Vec<_>>()
    };
    assert!(cuts(&project).is_empty());
    // Zoomed in around the middle: the lines at the bottom fall outside the frame.
    ok(&mut project, &library, By::PERSON, zoom_on(clip, 12.0));
    let found = cuts(&project);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].message.contains("zoom 1.20x (i"),
        "{}",
        found[0].message
    );
    assert!(
        found[0].message.contains("\"the alarm\" (s"),
        "{}",
        found[0].message
    );
    // Aimed at the lower part, the words stay in.
    let mut low = project.clone();
    let item = Item {
        what: What::Zoom {
            amount: 1.2,
            x: 0.5,
            y: 0.9,
            arrive: Frames(5),
            leave: Frames(5),
            ease: Ease::Soft,
        },
        ..low.timelines[0].items[0].clone()
    };
    ok(&mut low, &library, By::PERSON, Command::ChangeItem { item });
    assert!(cuts(&low).is_empty(), "{:#?}", cuts(&low));
    // A reframe: scale 1.5 aimed at the middle.
    let mut reframed = project.clone();
    let zoom = reframed.timelines[0].items[0].id;
    ok(
        &mut reframed,
        &library,
        By::PERSON,
        Command::RemoveItems { items: vec![zoom] },
    );
    ok(
        &mut reframed,
        &library,
        By::PERSON,
        Command::ChangeClips {
            clips: vec![clip],
            to: ClipChange {
                framing: Some(Framing {
                    scale: 1.5,
                    x: 0.5,
                    y: 0.5,
                }),
                ..Default::default()
            },
        },
    );
    let found = cuts(&reframed);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].message.contains("reframe"), "{}", found[0].message);
    // A box over the words hides them: nothing is cut.
    ok(
        &mut reframed,
        &library,
        By::PERSON,
        Command::AddItem {
            timeline: T,
            item: Item {
                id: ItemId(0),
                lane: LaneKind::Effects,
                row: 1,
                start: Anchor::Timeline(Frames(0)),
                end: End::After(Frames(100_000)),
                what: What::Cover {
                    place: Place::default(),
                    height: 0.3,
                },
                by_hand: vec![],
                inside: None,
            },
        },
    );
    assert!(cuts(&reframed).is_empty());
}

#[test]
fn warnings_name_things_the_way_a_person_would() {
    let (mut project, library, media) = setup();
    let ids = add_slices(&mut project, &library, &["the alarm"]);
    let clip = footage(
        &mut project,
        &library,
        By::PERSON,
        ids[0],
        media,
        &[(9.8, 20.3)],
    )[0];
    ok(
        &mut project,
        &library,
        By::PERSON,
        Command::AddItem {
            timeline: T,
            item: Item {
                id: ItemId(0),
                lane: LaneKind::Text,
                row: 0,
                start: Anchor::Moment {
                    clip,
                    at: seconds(11.0),
                },
                end: End::After(Frames(10)),
                what: What::Text {
                    text: "Wait".into(),
                    look: TextLook::default(),
                    place: Place::default(),
                    enter: Motion::default(),
                    leave: Motion::default(),
                },
                by_hand: vec![],
                inside: None,
            },
        },
    );
    let found = warnings(&project, &library);
    let short = found
        .iter()
        .find(|w| w.kind == WarningKind::ShortText)
        .expect("a short text");
    assert!(
        short.message.contains("label \"Wait\" (i"),
        "{}",
        short.message
    );
    assert!(
        short.message.contains("\"the alarm\" (s"),
        "{}",
        short.message
    );
}

// ---- Random commands ----

/// A small deterministic random number maker, so that a failure can be run again.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn pick<'a, X>(&mut self, list: &'a [X]) -> Option<&'a X> {
        (!list.is_empty()).then(|| &list[self.below(list.len())])
    }
    fn seconds(&mut self, from: f64, to: f64) -> f64 {
        from + (self.next() % 10_000) as f64 / 10_000.0 * (to - from)
    }
}

fn random_command(dice: &mut Dice, project: &Project, media: MediaId, with_items: bool) -> Command {
    let t = &project.timelines[0];
    let clips: Vec<ClipId> = t.main.iter().map(|c| c.id).collect();
    let live: Vec<&Clip> = t.main.iter().filter(|c| c.is_live()).collect();
    let cut: Vec<ClipId> = t
        .main
        .iter()
        .filter(|c| !c.is_live())
        .map(|c| c.id)
        .collect();
    let slice = dice.pick(&t.slices).map(|s| s.id);
    let some_clip = |dice: &mut Dice| dice.pick(&clips).copied().unwrap_or(ClipId(9999));
    let a = dice.seconds(0.0, 110.0);
    let b = a + dice.seconds(0.5, 9.0);
    match dice.below(if with_items { 17 } else { 14 }) {
        0 => Command::Insert {
            timeline: T,
            pieces: pieces(media, &[(a, b)]),
            at: match dice.below(4) {
                0 => InsertAt::Start,
                1 => InsertAt::End,
                2 => InsertAt::After(some_clip(dice)),
                _ => InsertAt::Frame(Frames(dice.below(600) as i64)),
            },
            slice: if dice.below(3) == 0 { None } else { slice },
        },
        1 => Command::Split {
            clip: some_clip(dice),
            at: seconds(a),
        },
        2 => Command::Cut {
            clip: some_clip(dice),
            spans: vec![span(a, b)],
            why: "r".into(),
        },
        3 => Command::Delete {
            clips: vec![some_clip(dice)],
            leave_gap: dice.below(2) == 0,
            why: "r".into(),
        },
        4 => Command::BringBack {
            clips: vec![dice.pick(&cut).copied().unwrap_or(some_clip(dice))],
        },
        5 => Command::Move {
            clips: vec![some_clip(dice)],
            after: if dice.below(4) == 0 {
                None
            } else {
                Some(some_clip(dice))
            },
        },
        6 => Command::MoveSlice {
            slice: slice.unwrap_or(SliceId(9999)),
            after: if dice.below(3) == 0 {
                None
            } else {
                dice.pick(&t.slices).map(|s| s.id)
            },
        },
        7 => Command::ChangeSlice {
            slice: slice.unwrap_or(SliceId(9999)),
            to: SliceChange {
                state: [
                    SliceState::Idea,
                    SliceState::Kept,
                    SliceState::Draft,
                    SliceState::Good,
                    SliceState::Dropped,
                ]
                .get(dice.below(5))
                .copied(),
                name: (dice.below(4) == 0).then(|| format!("n{}", dice.below(100))),
                why: None,
            },
        },
        8 => Command::AddSlices {
            timeline: T,
            slices: vec![idea("new")],
        },
        9 => Command::Freeze {
            clip: some_clip(dice),
            at: seconds(a),
            length: Frames(10),
        },
        10 => Command::ChangeClips {
            clips: vec![some_clip(dice)],
            to: ClipChange {
                volume: dice.below(2).eq(&0).then(|| dice.below(150) as u16),
                fade_in: dice.below(2).eq(&0).then_some(Frames(dice.below(8) as i64)),
                ..Default::default()
            },
        },
        11 => Command::Trim {
            clip: some_clip(dice),
            edge: if dice.below(2) == 0 {
                Edge::Start
            } else {
                Edge::End
            },
            to: seconds(a),
        },
        12 => Command::ShortenPauses {
            timeline: T,
            clips: if dice.below(2) == 0 {
                vec![]
            } else {
                vec![some_clip(dice)]
            },
            strength: Strength::Strong,
        },
        13 => {
            let picked = copy(t, &[some_clip(dice)], &[]);
            Command::Paste {
                timeline: T,
                at: Frames(dice.below(900) as i64),
                what: picked,
            }
        }
        14 => match dice.pick(&live) {
            Some(c) => zoom_on(c.id, c.start.seconds() + 0.1),
            None => zoom_on(ClipId(9999), 0.0),
        },
        15 => Command::RemoveItems {
            items: vec![dice.pick(&t.items).map(|i| i.id).unwrap_or(ItemId(9999))],
        },
        _ => Command::FixWords {
            media,
            first: WordKey(dice.below(12_000) as u32),
            last: WordKey(12_000),
            text: Some("w".into()),
        },
    }
}

/// What must hold after every command, whoever gave it.
fn check_rules(project: &Project, step: &str) {
    for t in &project.timelines {
        // Every clip's slice exists, and the clips of a slice are one run.
        for clip in &t.main {
            if let Some(s) = clip.slice {
                assert!(
                    t.slice(s).is_some(),
                    "{step}: c{} has a slice that is gone",
                    clip.id.0
                );
            }
        }
        for slice in &t.slices {
            let places: Vec<usize> = (0..t.main.len())
                .filter(|i| t.main[*i].slice == Some(slice.id))
                .collect();
            if let (Some(first), Some(last)) = (places.first(), places.last()) {
                assert_eq!(
                    places.len(),
                    last - first + 1,
                    "{step}: s{} is in pieces: {:?}",
                    slice.id.0,
                    t.main
                        .iter()
                        .map(|c| c.slice.map(|s| s.0))
                        .collect::<Vec<_>>()
                );
            }
            if slice.state == SliceState::Dropped {
                assert!(
                    t.main
                        .iter()
                        .all(|c| c.slice != Some(slice.id) || !c.is_live()),
                    "{step}: dropped s{} still plays",
                    slice.id.0
                );
            }
        }
        // The list follows Main.
        let first_clip = |s: &Slice| t.main.iter().position(|c| c.slice == Some(s.id));
        let order: Vec<usize> = t.slices.iter().filter_map(first_clip).collect();
        assert!(
            order.windows(2).all(|w| w[0] < w[1]),
            "{step}: the list is not in the order of Main"
        );
        // Names are not given out twice.
        let names: HashSet<SliceId> = t.slices.iter().map(|s| s.id).collect();
        assert_eq!(names.len(), t.slices.len(), "{step}");
    }
}

/// A good slice as a person sees it, without the fades and early sound that joins may change on its
/// first and last clip, and without where it sits.
fn seen(project: &Project, id: SliceId) -> (Vec<Clip>, Vec<Item>, Slice) {
    let t = &project.timelines[0];
    let mut clips: Vec<Clip> = t
        .main
        .iter()
        .filter(|c| c.slice == Some(id))
        .cloned()
        .collect();
    let last = clips.len().saturating_sub(1);
    for (i, c) in clips.iter_mut().enumerate() {
        if i == 0 || i == last {
            c.fade_in = Frames::ZERO;
            c.fade_out = Frames::ZERO;
            c.sound_early = Frames::ZERO;
        }
    }
    let on = |a: &Anchor| matches!(a, Anchor::Moment { clip, .. } if clips.iter().any(|c| c.id == *clip));
    let items = t
        .items
        .iter()
        .filter(|i| on(&i.start) || matches!(&i.end, End::At(a) if on(a)))
        .cloned()
        .collect();
    (clips.clone(), items, t.slice(id).unwrap().clone())
}

#[test]
fn random_commands_keep_slices_together_keep_every_clip_and_never_touch_a_good_one() {
    let mut accepted_by_claude = 0;
    let mut refused_for_good = 0;
    for seed in 1..=40u64 {
        let (mut project, library, media) = setup();
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        add_slices(&mut project, &library, &["a", "b", "c", "d"]);
        let ids: Vec<SliceId> = project.timelines[0].slices.iter().map(|s| s.id).collect();
        for (n, id) in ids.iter().enumerate() {
            let at = 10.0 + n as f64 * 25.0;
            footage(
                &mut project,
                &library,
                By::PERSON,
                *id,
                media,
                &[(at, at + 8.0)],
            );
        }
        for step in 0..120 {
            let command = random_command(&mut dice, &project, media, true);
            let by = if dice.below(2) == 0 {
                By::CLAUDE
            } else {
                By::PERSON
            };
            let label = format!("seed {seed} step {step} {by:?} {command:?}");
            let good: Vec<SliceId> = project.timelines[0]
                .slices
                .iter()
                .filter(|s| s.state == SliceState::Good)
                .map(|s| s.id)
                .collect();
            let before = project.clone();
            let seen_before: Vec<_> = good.iter().map(|g| seen(&project, *g)).collect();
            match go(&mut project, &library, by, command.clone()) {
                Err(e) => {
                    assert_eq!(
                        project, before,
                        "{label}: a refused command changed the project"
                    );
                    if e.code == "slice_is_good" {
                        refused_for_good += 1;
                    }
                }
                Ok(_) => {
                    check_rules(&project, &label);
                    if by.author == Author::Claude {
                        accepted_by_claude += 1;
                        let opened = matches!(&command, Command::ChangeSlice { slice, .. } if good.contains(slice));
                        for (g, was) in good.iter().zip(&seen_before) {
                            let now_state = project.timelines[0].slice(*g).map(|s| s.state);
                            if opened && now_state != Some(SliceState::Good) {
                                continue;
                            }
                            assert_eq!(
                                &seen(&project, *g),
                                was,
                                "{label}: Claude changed good s{}",
                                g.0
                            );
                        }
                    } else if !matches!(
                        command,
                        Command::ChangeSlice { .. } | Command::MoveSlice { .. }
                    ) {
                        // The person's edits never take "Good" away.
                        for g in &good {
                            assert_eq!(state_of(&project, *g), SliceState::Good, "{label}");
                        }
                    }
                    // Undo and redo see the same change.
                    let changes = compare(&before, &project);
                    // The counter is kept by the step, not by the changes.
                    let mut back = project.clone();
                    play(&mut back, &reversed(&changes));
                    back.next_id = before.next_id;
                    assert_eq!(
                        back, before,
                        "{label}: undo does not give the old project back"
                    );
                    let mut again = before.clone();
                    play(&mut again, &changes);
                    again.next_id = project.next_id;
                    assert_eq!(
                        again, project,
                        "{label}: redo does not give the new project back"
                    );
                }
            }
        }
    }
    assert!(accepted_by_claude > 300, "{accepted_by_claude}");
    assert!(
        refused_for_good > 20,
        "the good slices were hardly tried: {refused_for_good}"
    );
}

#[test]
fn random_cutting_and_moving_keeps_every_piece_of_footage() {
    for seed in 1..=30u64 {
        let (mut project, library, media) = setup();
        let mut dice = Dice(seed * 7919 + 1);
        add_slices(&mut project, &library, &["a", "b", "c"]);
        let ids: Vec<SliceId> = project.timelines[0].slices.iter().map(|s| s.id).collect();
        for (n, id) in ids.iter().enumerate() {
            let at = 10.0 + n as f64 * 30.0;
            footage(
                &mut project,
                &library,
                By::PERSON,
                *id,
                media,
                &[(at, at + 12.0)],
            );
        }
        let total = |p: &Project| -> i64 {
            main(p)
                .iter()
                .filter(|c| matches!(c.source, Source::Media(_)))
                .map(|c| c.length.0)
                .sum()
        };
        let all = total(&project);
        for step in 0..100 {
            let command = match dice.below(6) {
                0 => random_command(&mut dice, &project, media, false),
                _ => {
                    let c = random_command(&mut dice, &project, media, false);
                    // Only commands that cannot add or take away footage.
                    match c {
                        Command::Split { .. }
                        | Command::Cut { .. }
                        | Command::BringBack { .. }
                        | Command::Move { .. }
                        | Command::MoveSlice { .. }
                        | Command::ChangeSlice { .. } => c,
                        _ => Command::MoveSlice {
                            slice: ids[0],
                            after: None,
                        },
                    }
                }
            };
            if matches!(
                command,
                Command::Insert { .. }
                    | Command::Delete { .. }
                    | Command::Freeze { .. }
                    | Command::Trim { .. }
                    | Command::ShortenPauses { .. }
                    | Command::Paste { .. }
                    | Command::AddSlices { .. }
                    | Command::ChangeClips { .. }
            ) {
                continue;
            }
            let by = if dice.below(2) == 0 {
                By::CLAUDE
            } else {
                By::PERSON
            };
            let label = format!("seed {seed} step {step} {command:?}");
            if go(&mut project, &library, by, command).is_ok() {
                check_rules(&project, &label);
                assert_eq!(
                    total(&project),
                    all,
                    "{label}: footage was lost or made twice"
                );
            }
        }
    }
}
