//! Delete a stretch of time on every lane and close the gap (`Command::DeleteRange`).
//! The edit is 60 s at 30 fps (1800 frames). The stretch is frames 300 to 600 (10 s to 20 s).

mod common;

use common::*;

use editor_core::apply::By;
use editor_core::change::{compare, play, reversed};
use editor_core::*;

const T: TimelineId = TimelineId(1);

fn run(project: &mut Project, command: Command) -> Result<apply::Made, Refused> {
    apply(project, &Library::default(), By::PERSON, &command)
}

fn title(project: &mut Project, from: i64, length: i64) -> ItemId {
    let anchor = Anchor::Timeline(Frames(from));
    title_at(project, anchor, length)
}

fn title_at(project: &mut Project, start: Anchor, length: i64) -> ItemId {
    let item = Item {
        id: ItemId(0),
        lane: LaneKind::Text,
        row: 0,
        start,
        end: End::After(Frames(length)),
        what: What::Text {
            text: "Wait".into(),
            look: TextLook::default(),
            place: Place::default(),
            enter: Motion::default(),
            leave: Motion::default(),
        },
        by_hand: vec![],
        inside: None,
    };
    run(project, Command::AddItem { timeline: T, item })
        .unwrap()
        .items[0]
}

fn music(project: &mut Project, media: MediaId, from: i64, length: i64) -> ItemId {
    let item = Item {
        id: ItemId(0),
        lane: LaneKind::Music,
        row: 0,
        start: Anchor::Timeline(Frames(from)),
        end: End::After(Frames(length)),
        what: What::Sound {
            media,
            from: seconds(5.0),
            volume: 100,
            fade_in: Frames(0),
            fade_out: Frames(0),
            talk_percent: 100,
            under_talk_percent: 100,
        },
        by_hand: vec![],
        inside: None,
    };
    run(project, Command::AddItem { timeline: T, item })
        .unwrap()
        .items[0]
}

fn delete_range(project: &mut Project, from: i64, to: i64) -> Result<apply::Made, Refused> {
    run(
        project,
        Command::DeleteRange {
            timeline: T,
            from: Frames(from),
            to: Frames(to),
            why: "highlighted".into(),
        },
    )
}

/// Where an item plays now.
fn placed(project: &Project, id: ItemId) -> Option<(i64, i64)> {
    let t = &project.timelines[0];
    lay_out(t).item(id).map(|p| (p.from.0, p.to.0))
}

fn undoes(before: &Project, after: &Project) {
    let changes = compare(before, after);
    assert!(!changes.is_empty(), "nothing changed");
    let mut back = after.clone();
    play(&mut back, &reversed(&changes));
    back.next_id = before.next_id;
    assert_eq!(&back, before, "one undo gives the exact project back");
    let mut forward = before.clone();
    play(&mut forward, &changes);
    forward.next_id = after.next_id;
    assert_eq!(&forward, after, "redo");
}

#[test]
fn footage_is_cut_at_both_edges_and_the_gap_closes() {
    let (mut project, _) = with_stream(60.0, 720);
    let before = project.clone();
    delete_range(&mut project, 300, 600).unwrap();
    let t = &project.timelines[0];
    let layout = lay_out(t);
    assert_eq!(layout.main_length, Frames(1500));
    assert_eq!(layout.clips.len(), 2);
    // Just before the cut: 9.967 s of the file. Just after: 20 s.
    let (_, a) = layout.footage_at(t, Frames(299)).unwrap();
    let (_, b) = layout.footage_at(t, Frames(300)).unwrap();
    assert!((a.seconds() - 299.0 / 30.0).abs() < 1e-6, "{}", a.seconds());
    assert!((b.seconds() - 20.0).abs() < 1e-6, "{}", b.seconds());
    // The cut piece is still in the project, switched off.
    assert_eq!(t.main.iter().filter(|c| !c.is_live()).count(), 1);
    undoes(&before, &project);
}

#[test]
fn a_thing_wholly_inside_goes_and_one_before_stays() {
    let (mut project, _) = with_stream(60.0, 720);
    let before_stays = title(&mut project, 0, 200);
    let inside = title(&mut project, 350, 100);
    let exactly = title(&mut project, 300, 300);
    let before = project.clone();
    delete_range(&mut project, 300, 600).unwrap();
    assert_eq!(placed(&project, before_stays), Some((0, 200)));
    assert_eq!(placed(&project, inside), None);
    assert_eq!(placed(&project, exactly), None);
    assert!(project.timelines[0].item(inside).is_none());
    undoes(&before, &project);
}

#[test]
fn a_thing_straddling_the_start_is_shortened_to_the_edge() {
    let (mut project, _) = with_stream(60.0, 720);
    let id = title(&mut project, 200, 200); // 200..400
    let before = project.clone();
    delete_range(&mut project, 300, 600).unwrap();
    assert_eq!(placed(&project, id), Some((200, 300)));
    undoes(&before, &project);
}

#[test]
fn a_thing_straddling_the_end_loses_its_front_and_moves_up() {
    let (mut project, media) = with_stream(60.0, 720);
    let words = title(&mut project, 500, 300); // 500..800
    let sound = music(&mut project, media, 450, 300); // 450..750, plays the file from 5 s
    let before = project.clone();
    delete_range(&mut project, 300, 600).unwrap();
    assert_eq!(placed(&project, words), Some((300, 500)));
    assert_eq!(placed(&project, sound), Some((300, 450)));
    // The sound had played 150 frames (5 s) of itself before the stretch ended, so it goes on at 10 s.
    let t = &project.timelines[0];
    let What::Sound { from, .. } = &t.item(sound).unwrap().what else {
        panic!()
    };
    assert!((from.seconds() - 10.0).abs() < 1e-6, "{}", from.seconds());
    undoes(&before, &project);
}

#[test]
fn a_thing_spanning_the_whole_stretch_is_shorter_by_its_length() {
    let (mut project, _) = with_stream(60.0, 720);
    let id = title(&mut project, 100, 900); // 100..1000
    let after = title(&mut project, 700, 100);
    let before = project.clone();
    delete_range(&mut project, 300, 600).unwrap();
    assert_eq!(placed(&project, id), Some((100, 700)));
    assert_eq!(placed(&project, after), Some((400, 500)));
    undoes(&before, &project);
}

#[test]
fn a_thing_tied_to_footage_follows_it_up() {
    let (mut project, _) = with_stream(60.0, 720);
    let clip = project.timelines[0].main[0].id;
    // At 40 s of the file (frame 1200), 30 frames long; and one tied to 12 s, which is cut.
    let late = title_at(
        &mut project,
        Anchor::Moment {
            clip,
            at: seconds(40.0),
        },
        30,
    );
    let cut_one = title_at(
        &mut project,
        Anchor::Moment {
            clip,
            at: seconds(12.0),
        },
        30,
    );
    let before = project.clone();
    delete_range(&mut project, 300, 600).unwrap();
    assert_eq!(placed(&project, late), Some((900, 930)));
    assert_eq!(placed(&project, cut_one), None);
    undoes(&before, &project);
}

#[test]
fn animation_keys_inside_go_and_later_ones_move_up() {
    let (mut project, _) = with_stream(60.0, 720);
    let id = title(&mut project, 100, 1200);
    let only_inside = title(&mut project, 0, 1800);
    let keys = |frames: &[i64]| {
        frames
            .iter()
            .enumerate()
            .map(|(i, f)| Keyframe::at_frame(*f, i as f32 * 0.1, AnimEase::Linear))
            .collect::<Vec<_>>()
    };
    let add = |project: &mut Project, item: ItemId, frames: &[i64]| {
        run(
            project,
            Command::AddAnimation {
                timeline: T,
                target: Target::Item(item),
                property: Property::Opacity,
                keys: keys(frames),
                braces: vec![],
            },
        )
        .unwrap()
        .animations[0]
    };
    let a = add(&mut project, id, &[100, 300, 450, 700, 900]);
    let b = add(&mut project, only_inside, &[320, 580]);
    let before = project.clone();
    delete_range(&mut project, 300, 600).unwrap();
    let t = &project.timelines[0];
    let at: Vec<i64> = t
        .animation(a)
        .unwrap()
        .keys
        .iter()
        .map(|k| match k.at {
            Anchor::Timeline(f) => f.0,
            _ => panic!(),
        })
        .collect();
    // 300 sits at the start of the stretch, so it goes with it; 450 is inside; 700 and 900 move up.
    assert_eq!(at, vec![100, 400, 600]);
    assert!(
        t.animation(b).is_none(),
        "an animation with no keys left goes"
    );
    undoes(&before, &project);
}

#[test]
fn everything_in_one_go_is_one_undo() {
    let (mut project, media) = with_stream(60.0, 720);
    title(&mut project, 0, 200);
    title(&mut project, 350, 100);
    title(&mut project, 200, 200);
    title(&mut project, 500, 300);
    music(&mut project, media, 450, 300);
    let before = project.clone();
    delete_range(&mut project, 0, 1800).unwrap();
    let t = &project.timelines[0];
    assert_eq!(lay_out(t).main_length, Frames(0));
    assert!(t.items.is_empty() || lay_out(t).items.is_empty());
    undoes(&before, &project);
}

#[test]
fn an_empty_or_backwards_stretch_is_refused() {
    let (mut project, _) = with_stream(60.0, 720);
    assert!(delete_range(&mut project, 300, 300).is_err());
    assert!(delete_range(&mut project, 600, 300).is_err());
    assert!(delete_range(&mut project, 4000, 4100).is_err());
}
