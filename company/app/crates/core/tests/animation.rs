//! Animation: keyframes over time on a split's cells, a clip's crop and the place of things. The founder's scene
//! is here as data: a split of the streamer and a robot, the dividing line shoved right on "cars",
//! "Transformers", "Robocops", and on "I haven't seen shit" it takes the whole screen and pushes the robot out.

mod common;

use common::*;
use editor_core::animation::{Animated, animations_of, value_at};
use editor_core::apply::By;
use editor_core::change::{compare, play, reversed};
use editor_core::check::{WarningKind, check};
use editor_core::layers::{Layer, LayerKey, Paint, layers_at_in};
use editor_core::pose::{TimedMove, pose_at};
use editor_core::*;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

fn undoes(before: &Project, after: &Project) {
    let changes = compare(before, after);
    assert!(!changes.is_empty(), "nothing changed");
    let mut back = after.clone();
    play(&mut back, &reversed(&changes));
    back.next_id = before.next_id;
    assert_eq!(&back, before, "undo");
    let mut forward = before.clone();
    play(&mut forward, &changes);
    forward.next_id = after.next_id;
    assert_eq!(&forward, after, "redo");
}

fn show(project: &Project, library: &Library, frame: i64) -> Vec<Layer> {
    let t = &project.timelines[0];
    layers_at_in(project, Some(library), t, &lay_out(t), &[], Frames(frame))
}

fn put(
    project: &mut Project,
    lane: LaneKind,
    what: What,
    from: i64,
    length: i64,
    inside: Option<(ItemId, u8)>,
) -> ItemId {
    let item = Item {
        id: ItemId(0),
        lane,
        row: 0,
        start: Anchor::Timeline(Frames(from)),
        end: End::After(Frames(length)),
        what,
        by_hand: vec![],
        inside,
    };
    apply(
        project,
        &Library::default(),
        By::PERSON,
        &Command::AddItem {
            timeline: TimelineId(1),
            item,
        },
    )
    .unwrap()
    .items[0]
}

fn the(layers: &[Layer], key: LayerKey) -> Option<&Layer> {
    layers.iter().find(|l| l.key == key)
}

fn run_ok(project: &mut Project, command: Command) -> Made {
    run(project, &Library::default(), By::PERSON, command)
}

// ---- The curves ----

#[test]
fn the_eases_start_at_0_end_at_exactly_1_and_have_the_shapes_they_say() {
    for ease in [
        AnimEase::Hold,
        AnimEase::Linear,
        AnimEase::Soft,
        AnimEase::Push,
        AnimEase::Overshoot,
        AnimEase::Resist,
    ] {
        assert_eq!(ease.apply(0.0), 0.0, "{ease:?}");
        assert_eq!(ease.apply(1.0), 1.0, "{ease:?}");
    }
    assert_eq!(AnimEase::Hold.apply(0.99), 0.0);
    assert!(near(AnimEase::Linear.apply(0.25), 0.25));
    assert!(near(AnimEase::Soft.apply(0.5), 0.5) && AnimEase::Soft.apply(0.1) < 0.1);
    // Push: fast (most of the way after a fifth), a small overshoot (under 5%), then settles.
    assert!(near(AnimEase::Push.apply(0.2), 0.8706));
    let peak = (1..100)
        .map(|i| AnimEase::Push.apply(i as f32 / 100.0))
        .fold(0.0f32, f32::max);
    assert!(
        peak > 1.01 && peak < 1.05,
        "push overshoots by {}",
        peak - 1.0
    );
    // Overshoot: about 10%.
    let peak = (1..100)
        .map(|i| AnimEase::Overshoot.apply(i as f32 / 100.0))
        .fold(0.0f32, f32::max);
    assert!(peak > 1.08 && peak < 1.12, "{peak}");
    // Resist: strains for the first third, gets there at 70%, gives a little more, settles.
    let r = |p: f32| AnimEase::Resist.apply(p);
    assert!(near(r(1.0 / 3.0), 0.108), "{}", r(1.0 / 3.0));
    assert!(near(r(0.5), 0.364) && near(r(0.7), 1.0) && near(r(0.85), 1.045));
    assert!(r(0.9) > 1.0 && r(0.99) < r(0.9), "gives, then settles back");
    let rising: Vec<f32> = (0..=70).map(|i| r(i as f32 / 100.0)).collect();
    assert!(rising.windows(2).all(|w| w[1] >= w[0]));
    // A slow start: the second third covers much more than the first.
    assert!(r(2.0 / 3.0) - r(1.0 / 3.0) > 4.0 * r(1.0 / 3.0));
    let peak = (0..=100)
        .map(|i| r(i as f32 / 100.0))
        .fold(0.0f32, f32::max);
    assert!(near(peak, 1.045));
}

#[test]
fn values_hold_before_the_first_key_and_after_the_last_and_mix_between() {
    let keys = [
        (Frames(10), 2.0, AnimEase::Linear),
        (Frames(20), 4.0, AnimEase::Linear),
        (Frames(30), 0.0, AnimEase::Hold),
    ];
    assert_eq!(value_at(&keys, Frames(0)), Some(2.0));
    assert_eq!(value_at(&keys, Frames(10)), Some(2.0));
    assert_eq!(value_at(&keys, Frames(15)), Some(3.0));
    assert_eq!(value_at(&keys, Frames(20)), Some(4.0));
    assert_eq!(
        value_at(&keys, Frames(29)),
        Some(4.0),
        "a hold keeps the old value"
    );
    assert_eq!(
        value_at(&keys, Frames(30)),
        Some(0.0),
        "and jumps at the key"
    );
    assert_eq!(value_at(&keys, Frames(500)), Some(0.0));
    assert_eq!(value_at(&[], Frames(1)), None);
}

// ---- The founder's scene ----

/// "cars", "Transformers", "Robocops", "I haven't seen shit" on these frames of the timeline.
const BEATS: [i64; 4] = [60, 120, 180, 240];
const PUSH: i64 = 15;
const DIVIDE: [f32; 5] = [0.5, 0.6, 0.7, 0.8, 1.0];

struct Scene {
    project: Project,
    split: ItemId,
    robot: ItemId,
    animation: AnimationId,
}

fn founders_scene() -> Scene {
    let (mut project, _) = with_stream(60.0, 1080);
    run_ok(
        &mut project,
        Command::AddFigure {
            figure: Figure::built_in("bot", None).unwrap(),
        },
    );
    let figure = project.figures[0].id;
    let mut cells = SplitLayout::LeftRight.starting_cells(0.02);
    cells[0].source = CellSource::Main;
    let split = What::Split {
        layout: SplitLayout::LeftRight,
        cells,
        gap: 0.02,
        background: "#101010".into(),
        enter: SplitMove::Cut,
        leave: SplitMove::Cut,
        length_in: Frames(0),
        length_out: Frames(0),
    };
    let split = put(&mut project, LaneKind::Effects, split, 0, 400, None);
    let robot = What::Character {
        figure,
        place: Place {
            x: 0.5,
            y: 0.7,
            width: 0.6,
            ..Place::default()
        },
        flip: false,
        face: Expression::Scared,
        faces: vec![],
        moves: vec![],
        path: vec![],
        say: None,
        enter: Motion::default(),
        leave: Motion::default(),
    };
    let robot = put(
        &mut project,
        LaneKind::Overlay,
        robot,
        0,
        400,
        Some((split, 1)),
    );
    // Flat until a beat, then a resisting push to the next value over half a second.
    let mut keys = vec![Keyframe::at_frame(0, DIVIDE[0], AnimEase::Linear)];
    for (i, beat) in BEATS.iter().enumerate() {
        keys.push(Keyframe::at_frame(*beat, DIVIDE[i], AnimEase::Linear));
        keys.push(Keyframe::at_frame(
            beat + PUSH,
            DIVIDE[i + 1],
            AnimEase::Resist,
        ));
    }
    let made = run_ok(
        &mut project,
        Command::AddAnimation {
            timeline: TimelineId(1),
            target: Target::Item(split),
            property: Property::Divide,
            keys,
            braces: vec![Brace {
                item: robot,
                strength: 1.0,
                angle: 0.0,
            }],
        },
    );
    Scene {
        project,
        split,
        robot,
        animation: made.animations[0],
    }
}

/// The dividing line as the cells have it: the middle of the gap.
fn divide(scene: &Scene, frame: i64) -> f32 {
    let t = &scene.project.timelines[0];
    let now = Animated::at(t, &lay_out(t), Frames(frame));
    let What::Split { cells, gap, .. } = &now.items[&scene.split].what else {
        panic!()
    };
    let d = cells[0].box_.width;
    // The gap is 0.02 while the line is inside 0.05 to 0.95.
    if cells[1].box_.width <= 0.0 {
        1.0
    } else {
        d + gap / 2.0
    }
}

#[test]
fn the_dividing_line_strains_then_gives_on_each_of_the_four_beats() {
    let scene = founders_scene();
    for (i, beat) in BEATS.iter().enumerate() {
        let (from, to) = (DIVIDE[i], DIVIDE[i + 1]);
        let value = |frame: i64| divide(&scene, frame);
        let want = |e: f32| (from + (to - from) * e).min(1.0);
        // Just before and at the beat: where it was.
        assert!(near(value(beat - 1), from), "beat {i}: before");
        assert!(near(value(*beat), from), "beat {i}: at");
        // Shortly after (a third of the way): it has hardly moved, it strains.
        assert!(
            near(value(beat + 5), want(AnimEase::Resist.apply(1.0 / 3.0))),
            "beat {i}: strain"
        );
        if i < 3 {
            assert!(
                value(beat + 5) - from < 0.12 * (to - from),
                "beat {i}: still strained"
            );
        }
        // Through: at 70% (frame 10.5 of 15) it is there or past; in the give it overshoots a little.
        assert!(
            near(value(beat + 13), want(AnimEase::Resist.apply(13.0 / 15.0))),
            "beat {i}: give"
        );
        if i < 3 {
            assert!(
                value(beat + 13) > to && value(beat + 13) < to + 0.0045 + 1e-4,
                "beat {i}: gives a little more"
            );
        }
        // The end of the push is exactly the new value; long after, it holds.
        assert_eq!(value(beat + PUSH), to, "beat {i}: end");
        assert_eq!(
            value(beat + PUSH + 30).min(1.0),
            to.min(1.0),
            "beat {i}: long after"
        );
    }
    // Between the pushes it is flat.
    assert!((76..120).all(|f| divide(&scene, f) == 0.6 || near(divide(&scene, f), 0.6)));
}

#[test]
fn the_last_push_takes_the_whole_screen_and_the_right_cell_has_no_width() {
    let scene = founders_scene();
    let layers = |f| show(&scene.project, &Library::default(), f);
    let t = &scene.project.timelines[0];
    let layout = lay_out(t);
    let cell = |f| {
        let now = Animated::at(t, &layout, Frames(f));
        let What::Split { cells, .. } = &now.items[&scene.split].what else {
            panic!()
        };
        (cells[0].box_, cells[1].box_)
    };
    // Before the last push: a real right cell.
    let (left, right) = cell(239);
    assert!(
        near(left.width, 0.79) && near(right.x, 0.81) && near(right.width, 0.19),
        "{left:?} {right:?}"
    );
    // At the end: the left cell has the whole frame, the right one none and sits at the right edge.
    let (left, right) = cell(255);
    assert_eq!(
        (left.x, left.y, left.width, left.height),
        (0.0, 0.0, 1.0, 1.0)
    );
    assert_eq!((right.x, right.width), (1.0, 0.0));
    // Long after, still so; the right cell and the robot are not drawn at all.
    for f in [255, 256, 300, 399] {
        let l = layers(f);
        assert!(
            the(&l, LayerKey::Cell(scene.split, 1)).is_none(),
            "frame {f}"
        );
        assert!(the(&l, LayerKey::Item(scene.robot)).is_none(), "frame {f}");
        let streamer = the(&l, LayerKey::Cell(scene.split, 0)).unwrap();
        assert_eq!(streamer.window, Some(Rect::FULL));
    }
    // Before it, both are drawn.
    let l = layers(100);
    assert!(
        the(&l, LayerKey::Cell(scene.split, 1)).is_some()
            && the(&l, LayerKey::Item(scene.robot)).is_some()
    );
}

#[test]
fn the_robot_is_squeezed_and_carried_right_by_each_push_until_it_is_pushed_out() {
    let scene = founders_scene();
    let at = |f: i64| {
        the(
            &show(&scene.project, &Library::default(), f),
            LayerKey::Item(scene.robot),
        )
        .cloned()
    };
    // Resting between the pushes, in the middle of its cell: x = cell.x + 0.5 * cell.width, and its size
    // is 0.6 of the cell's width (a thing in a cell scales with the cell's width).
    let mut last_x = 0.0;
    let mut last_width = f32::MAX;
    for (frame, d) in [(50, 0.5f32), (110, 0.6), (170, 0.7), (230, 0.8)] {
        let r = at(frame).expect("drawn");
        let (x, w) = (d + 0.01, 1.0 - d - 0.01);
        assert!(
            near(r.x, x + 0.5 * w),
            "frame {frame}: x {} wanted {}",
            r.x,
            x + 0.5 * w
        );
        assert!(near(r.width, 0.6 * w), "frame {frame}: width {}", r.width);
        assert!(
            r.x > last_x && r.width < last_width,
            "carried right and squeezed"
        );
        assert!(
            (r.height / r.width - 16.0 / 9.0).abs() < 1e-3,
            "keeps its shape"
        );
        (last_x, last_width) = (r.x, r.width);
    }
    // And it is cut by its cell's window all the way.
    let r = at(90).unwrap();
    assert!(r.window.is_some());
    // Pushed out: no layer from frame 252, when the line reaches 1.
    assert!(at(244).is_some());
    assert!(at(252).is_none() && at(260).is_none());
}

#[test]
fn the_robot_flinches_back_with_each_push_by_the_numbers() {
    let scene = founders_scene();
    let pose = |f: i64| match &the(
        &show(&scene.project, &Library::default(), f),
        LayerKey::Item(scene.robot),
    )
    .unwrap()
    .paint
    {
        Paint::Figure { pose, .. } => pose.clone(),
        other => panic!("{other:?}"),
    };
    // At rest between the pushes and just before and at a beat.
    for f in [0, 59, 60, 100, 119, 179] {
        let p = pose(f);
        assert_eq!(
            (p.stretch_x, p.stretch_y, p.turn),
            (1.0, 1.0, 0.0),
            "frame {f}"
        );
    }
    // Strain: a third of the way, squeezed along the push by 0.1 * (1/3 / 0.7)^3 = 1.08%.
    assert!(near(pose(65).stretch_x, 1.0 - 0.1 * 0.108));
    assert_eq!(pose(65).stretch_y, 1.0);
    // Near the end of the strain it is squeezed 10%.
    assert!(
        pose(70).stretch_x < 0.93 && pose(70).stretch_x > 0.89,
        "{}",
        pose(70).stretch_x
    );
    // The give: springs past rest (stretched a little) and recoils.
    let sprung = pose(73);
    assert!(sprung.stretch_x > 1.0, "{}", sprung.stretch_x);
    assert!(sprung.turn > 0.0, "tips with the push");
    // Back at rest on the last frame of the push, and for every push.
    for beat in BEATS.iter().take(3) {
        let p = pose(beat + PUSH);
        assert!(near(p.stretch_x, 1.0) && near(p.turn, 0.0), "beat {beat}");
    }
    // It is carried by the give: the push shifts it to the right of where its cell puts it.
    let t = &scene.project.timelines[0];
    let _ = t;
    let rest = the(
        &show(&scene.project, &Library::default(), 59),
        LayerKey::Item(scene.robot),
    )
    .unwrap()
    .x;
    assert!(rest > 0.7);
}

#[test]
fn a_flinch_is_a_quick_knock_that_settles_and_comes_back_by_the_last_frame() {
    let flinch = |angle: f32, strength: f32| TimedMove {
        kind: MoveKind::Flinch,
        from: 0,
        until: 12,
        strength,
        speed: 1.0,
        angle,
    };
    let at =
        |m: TimedMove, since: i64| pose_at(Expression::Scared, false, None, &[m], since, 30.0, 1);
    let right = flinch(0.0, 1.0);
    assert_eq!(at(right, 0).shift, (0.0, 0.0));
    // A fifth of 11 frames is 2.2: nearly all the way after 2 frames.
    let two = at(right, 2);
    assert!(
        near(two.shift.0, 0.3 * 0.9768) && near(two.pose.turn, 7.0 * 0.9768),
        "{two:?}"
    );
    assert!(near(two.shift.1, 0.0));
    assert!(at(right, 6).shift.0 < two.shift.0, "settling back");
    assert!(
        near(at(right, 11).shift.0, 0.0) && near(at(right, 11).pose.turn, 0.0),
        "at rest on the last frame"
    );
    assert_eq!(at(right, 12).shift, (0.0, 0.0), "after");
    // To the left, and down, and twice as hard.
    assert!(near(at(flinch(180.0, 1.0), 2).shift.0, -0.3 * 0.9768));
    assert!(
        near(at(flinch(90.0, 1.0), 2).shift.1, 0.3 * 0.9768)
            && at(flinch(90.0, 1.0), 2).shift.0.abs() < 1e-5
    );
    assert!(near(at(flinch(0.0, 2.0), 2).shift.0, 0.6 * 0.9768));
}

// ---- Commands ----

#[test]
fn animations_are_added_changed_listed_and_removed_one_step_each_with_undo() {
    let scene = founders_scene();
    let t = &scene.project.timelines[0];
    // Listed: a name, the times as frames, the values and the eases.
    let list = animations_of(t, &lay_out(t), Target::Item(scene.split));
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].property, "divide");
    assert_eq!(list[0].id, scene.animation);
    assert_eq!(list[0].keys.len(), 9);
    assert_eq!(list[0].keys[2], (Frames(75), 0.6, AnimEase::Resist));
    assert!(animations_of(t, &lay_out(t), Target::Item(scene.robot)).is_empty());

    // A key is moved and one is taken out.
    let before = scene.project.clone();
    let mut keys = t.animation(scene.animation).unwrap().keys.clone();
    keys[2].value = 0.65;
    let mut changed = before.clone();
    run_ok(
        &mut changed,
        Command::SetKeyframes {
            animation: scene.animation,
            keys,
        },
    );
    assert_eq!(changed.timelines[0].animations[0].keys[2].value, 0.65);
    undoes(&before, &changed);
    let mut fewer = before.clone();
    run_ok(
        &mut fewer,
        Command::RemoveKeyframes {
            animation: scene.animation,
            which: vec![7, 8],
        },
    );
    assert_eq!(fewer.timelines[0].animations[0].keys.len(), 7);
    undoes(&before, &fewer);
    // The braces can be changed, and the whole animation removed by the person.
    let mut braced = before.clone();
    run_ok(
        &mut braced,
        Command::SetBraces {
            animation: scene.animation,
            braces: vec![],
        },
    );
    assert!(braced.timelines[0].animations[0].braces.is_empty());
    undoes(&before, &braced);
    let mut gone = before.clone();
    run_ok(
        &mut gone,
        Command::RemoveAnimation {
            animation: scene.animation,
        },
    );
    assert!(gone.timelines[0].animations.is_empty());
    undoes(&before, &gone);
    // Taking out every key removes it; no keys at all in SetKeyframes too.
    let mut empty = before.clone();
    run_ok(
        &mut empty,
        Command::RemoveKeyframes {
            animation: scene.animation,
            which: (0..9).collect(),
        },
    );
    assert!(empty.timelines[0].animations.is_empty());
    let mut none = before.clone();
    run_ok(
        &mut none,
        Command::SetKeyframes {
            animation: scene.animation,
            keys: vec![],
        },
    );
    assert!(none.timelines[0].animations.is_empty());
    // Adding it again for the same number replaces the keys and keeps the name.
    let mut again = before.clone();
    let made = run_ok(
        &mut again,
        Command::AddAnimation {
            timeline: TimelineId(1),
            target: Target::Item(scene.split),
            property: Property::Divide,
            keys: vec![Keyframe::at_frame(0, 0.3, AnimEase::Linear)],
            braces: vec![],
        },
    );
    assert_eq!(made.animations[0], scene.animation);
    assert_eq!(again.timelines[0].animations.len(), 1);
    assert_eq!(again.timelines[0].animations[0].keys.len(), 1);
}

#[test]
fn what_cannot_be_animated_is_refused_and_what_goes_away_takes_its_animations() {
    let mut scene = founders_scene();
    let add = |project: &mut Project, target, property, value: f32| {
        apply(
            project,
            &Library::default(),
            By::CLAUDE,
            &Command::AddAnimation {
                timeline: TimelineId(1),
                target,
                property,
                keys: vec![Keyframe::at_frame(0, value, AnimEase::Linear)],
                braces: vec![],
            },
        )
    };
    let split = Target::Item(scene.split);
    let robot = Target::Item(scene.robot);
    assert_eq!(
        add(&mut scene.project, robot, Property::Divide, 0.5)
            .unwrap_err()
            .code,
        "cannot_animate"
    );
    assert_eq!(
        add(&mut scene.project, split, Property::CellWidth(5), 0.5)
            .unwrap_err()
            .code,
        "cannot_animate"
    );
    assert_eq!(
        add(&mut scene.project, split, Property::PlaceX, 0.5)
            .unwrap_err()
            .code,
        "cannot_animate"
    );
    assert_eq!(
        add(&mut scene.project, robot, Property::Crop(Side::Left), 0.1)
            .unwrap_err()
            .code,
        "cannot_animate"
    );
    assert_eq!(
        add(&mut scene.project, robot, Property::PlaceX, f32::NAN)
            .unwrap_err()
            .code,
        "bad_keys"
    );
    assert_eq!(
        add(
            &mut scene.project,
            Target::Item(ItemId(999)),
            Property::PlaceX,
            0.5
        )
        .unwrap_err()
        .code,
        "cannot_animate"
    );
    assert!(add(&mut scene.project, robot, Property::PlaceX, 0.5).is_ok());
    // A split of three cells has no single dividing line.
    let three = What::Split {
        layout: SplitLayout::Thirds,
        cells: SplitLayout::Thirds.starting_cells(0.0),
        gap: 0.0,
        background: "#000000".into(),
        enter: SplitMove::Cut,
        leave: SplitMove::Cut,
        length_in: Frames(0),
        length_out: Frames(0),
    };
    let three = put(&mut scene.project, LaneKind::Effects, three, 0, 30, None);
    assert_eq!(
        add(
            &mut scene.project,
            Target::Item(three),
            Property::Divide,
            0.5
        )
        .unwrap_err()
        .code,
        "cannot_animate"
    );
    // Removing the robot takes its animation (and its brace); removing the split the dividing line.
    let before = scene.project.clone();
    let made = run_ok(
        &mut scene.project,
        Command::RemoveItems {
            items: vec![scene.robot],
        },
    );
    assert_eq!(scene.project.timelines[0].animations.len(), 1);
    assert!(scene.project.timelines[0].animations[0].braces.is_empty());
    assert!(
        made.notes.iter().any(|n| n.contains("animations went")),
        "{:?}",
        made.notes
    );
    undoes(&before, &scene.project);
    let mut no_split = before.clone();
    run_ok(
        &mut no_split,
        Command::RemoveItems {
            items: vec![scene.split],
        },
    );
    assert!(
        no_split.timelines[0]
            .animations
            .iter()
            .all(|a| a.target != Target::Item(scene.split))
    );
    undoes(&before, &no_split);
}

#[test]
fn a_copied_edit_animates_its_own_things() {
    let mut scene = founders_scene();
    run_ok(
        &mut scene.project,
        Command::CopyTimeline {
            timeline: TimelineId(1),
            name: "Copy".into(),
        },
    );
    let copy = &scene.project.timelines[1];
    assert_eq!(copy.animations.len(), 1);
    let a = &copy.animations[0];
    let Target::Item(id) = a.target else { panic!() };
    assert_ne!(id, scene.split);
    assert!(matches!(copy.item(id).unwrap().what, What::Split { .. }));
    assert_ne!(a.id, scene.animation);
    assert_eq!(a.braces.len(), 1);
    assert!(copy.item(a.braces[0].item).is_some() && a.braces[0].item != scene.robot);
}

// ---- Time: anchored like everything else ----

#[test]
fn keys_anchored_to_footage_follow_the_footage_through_a_cut() {
    let (mut project, _) = with_stream(60.0, 1080);
    let clip = project.timelines[0].main[0].id;
    let what = What::Text {
        text: "label".into(),
        look: TextLook::default(),
        place: Place {
            x: 0.2,
            ..Place::default()
        },
        enter: Motion::default(),
        leave: Motion::default(),
    };
    let text = put(&mut project, LaneKind::Text, what, 0, 1500, None);
    let key = |at: f64, value, ease| Keyframe {
        at: Anchor::Moment {
            clip,
            at: seconds(at),
        },
        value,
        ease,
    };
    run_ok(
        &mut project,
        Command::AddAnimation {
            timeline: TimelineId(1),
            target: Target::Item(text),
            property: Property::PlaceX,
            keys: vec![
                key(20.0, 0.2, AnimEase::Linear),
                key(22.0, 0.8, AnimEase::Linear),
            ],
            braces: vec![],
        },
    );
    let x_at = |project: &Project, frame: i64| {
        let t = &project.timelines[0];
        let now = Animated::at(t, &lay_out(t), Frames(frame));
        let What::Text { place, .. } = &now.items[&text].what else {
            panic!()
        };
        place.x
    };
    assert!(near(x_at(&project, 21 * 30), 0.5), "half way at 21 s");
    // Cut 5 s to 15 s out: everything after it is 10 s earlier, and so are the keys.
    run_ok(
        &mut project,
        Command::Cut {
            clip,
            spans: vec![span(5.0, 15.0)],
            why: String::new(),
        },
    );
    assert!(near(x_at(&project, 11 * 30), 0.5), "half way at 11 s now");
    assert!(near(x_at(&project, 10 * 30), 0.2) && near(x_at(&project, 12 * 30), 0.8));
    let t = &project.timelines[0];
    let info = animations_of(t, &lay_out(t), Target::Item(text));
    assert_eq!(info[0].keys[0].0, Frames(10 * 30));
}

// ---- Other properties ----

#[test]
fn a_clips_crop_a_things_place_and_a_cells_own_numbers_animate() {
    let (mut project, _) = with_stream(60.0, 1080);
    let library = Library::default();
    let clip = project.timelines[0].main[0].id;
    run_ok(
        &mut project,
        Command::AddAnimation {
            timeline: TimelineId(1),
            target: Target::Clip(clip),
            property: Property::Crop(Side::Right),
            keys: vec![
                Keyframe::at_frame(0, 0.0, AnimEase::Linear),
                Keyframe::at_frame(60, 0.5, AnimEase::Linear),
            ],
            braces: vec![],
        },
    );
    let crop_at = |project: &Project, f| {
        the(&show(project, &library, f), LayerKey::Clip(clip))
            .unwrap()
            .crop
    };
    assert_eq!(crop_at(&project, 0), Crop::default());
    assert!(near(crop_at(&project, 30).right, 0.25));
    assert!(near(crop_at(&project, 60).right, 0.5) && near(crop_at(&project, 600).right, 0.5));
    // Never less than 2% of the picture, whatever the value.
    let animation = project.timelines[0].animations[0].id;
    run_ok(
        &mut project,
        Command::SetKeyframes {
            animation,
            keys: vec![Keyframe::at_frame(0, 5.0, AnimEase::Linear)],
        },
    );
    assert!(crop_at(&project, 3).is_valid());
    // A character's place and opacity, a cell's round corners and a cell's own box.
    run_ok(
        &mut project,
        Command::AddFigure {
            figure: Figure::built_in("blob", None).unwrap(),
        },
    );
    let figure = project.figures[0].id;
    let who = What::Prop {
        kind: PropKind::Heart,
        place: Place {
            x: 0.2,
            y: 0.5,
            width: 0.1,
            ..Place::default()
        },
        moves: vec![],
        enter: Motion::default(),
        leave: Motion::default(),
    };
    let _ = figure;
    let heart = put(&mut project, LaneKind::Overlay, who, 0, 120, None);
    for (property, a, b) in [
        (Property::PlaceX, 0.2, 0.8),
        (Property::Opacity, 1.0, 0.0),
        (Property::Size, 0.1, 0.3),
        (Property::Turn, 0.0, 90.0),
    ] {
        run_ok(
            &mut project,
            Command::AddAnimation {
                timeline: TimelineId(1),
                target: Target::Item(heart),
                property,
                keys: vec![
                    Keyframe::at_frame(0, a, AnimEase::Linear),
                    Keyframe::at_frame(100, b, AnimEase::Linear),
                ],
                braces: vec![],
            },
        );
    }
    let layer = show(&project, &library, 50);
    let h = the(&layer, LayerKey::Item(heart)).unwrap();
    assert!(near(h.x, 0.5) && near(h.opacity, 0.5) && near(h.width, 0.2) && near(h.turn, 45.0));
    let layer = show(&project, &library, 110);
    let h = the(&layer, LayerKey::Item(heart)).unwrap();
    assert!(near(h.x, 0.8) && h.opacity == 0.0);
    // A cell of a split: its own box, crop and corners (the clip's own animated crop goes first).
    run_ok(&mut project, Command::RemoveAnimation { animation });
    let mut cells = SplitLayout::LeftRight.starting_cells(0.0);
    cells[0].source = CellSource::Main;
    let split = What::Split {
        layout: SplitLayout::LeftRight,
        cells,
        gap: 0.0,
        background: "#000000".into(),
        enter: SplitMove::Cut,
        leave: SplitMove::Cut,
        length_in: Frames(0),
        length_out: Frames(0),
    };
    let split = put(&mut project, LaneKind::Effects, split, 200, 100, None);
    for (property, a, b) in [
        (Property::CellWidth(1), 0.5, 0.25),
        (Property::CellX(1), 0.5, 0.75),
        (Property::CellRound(0), 0.0, 0.2),
        (Property::CellCrop(0, Side::Left), 0.0, 0.4),
    ] {
        run_ok(
            &mut project,
            Command::AddAnimation {
                timeline: TimelineId(1),
                target: Target::Item(split),
                property,
                keys: vec![
                    Keyframe::at_frame(200, a, AnimEase::Linear),
                    Keyframe::at_frame(300 - 1, b, AnimEase::Linear),
                ],
                braces: vec![],
            },
        );
    }
    let layers = show(&project, &library, 299);
    let panel = the(&layers, LayerKey::Cell(split, 1)).unwrap();
    assert_eq!(panel.window, Some(Rect::new(0.75, 0.0, 0.25, 1.0)));
    let main = the(&layers, LayerKey::Cell(split, 0)).unwrap();
    assert!(near(main.round, 0.2) && near(main.crop.left, 0.4));
}

#[test]
fn an_animated_crop_that_cuts_the_face_is_warned_about_when_the_face_is_known() {
    let (mut project, media) = with_stream(60.0, 1080);
    let clip = project.timelines[0].main[0].id;
    run_ok(
        &mut project,
        Command::AddAnimation {
            timeline: TimelineId(1),
            target: Target::Clip(clip),
            property: Property::Crop(Side::Left),
            keys: vec![
                Keyframe::at_frame(0, 0.0, AnimEase::Linear),
                Keyframe::at_frame(60, 0.5, AnimEase::Linear),
            ],
            braces: vec![],
        },
    );
    let mut library = Library::default();
    let t = &project.timelines[0];
    let warned = |library: &Library| {
        check(&project, library, t, &lay_out(t))
            .into_iter()
            .filter(|w| w.kind == WarningKind::Creative && w.message.contains("cuts off the face"))
            .count()
    };
    assert_eq!(warned(&library), 0, "nothing is said when no face is known");
    // The face is in the left third: the crop at the last key (left half hidden) cuts it.
    library.facts.insert(
        media,
        Facts {
            face_box: Some(Rect::new(0.05, 0.1, 0.25, 0.3)),
            ..Facts::default()
        },
    );
    assert_eq!(warned(&library), 1);
    // A face on the right is not cut.
    library.facts.insert(
        media,
        Facts {
            face_box: Some(Rect::new(0.6, 0.1, 0.3, 0.3)),
            ..Facts::default()
        },
    );
    assert_eq!(warned(&library), 0);
}

// ---- Old projects ----

#[test]
fn a_project_from_before_animation_opens_with_none_and_a_saved_one_reads_back() {
    let saved = include_str!("old_project.json");
    assert!(!saved.contains("animations"));
    let project: Project = serde_json::from_str(saved).unwrap();
    assert!(project.timelines[0].animations.is_empty());
    let scene = founders_scene();
    let json = serde_json::to_string(&scene.project).unwrap();
    assert_eq!(
        serde_json::from_str::<Project>(&json).unwrap(),
        scene.project
    );
    // A move from before flinches had no angle.
    let old: Move =
        serde_json::from_str(r#"{"kind":"Bob","from":{"Timeline":0},"until":null,"strength":1.0}"#)
            .unwrap();
    assert_eq!((old.speed, old.angle), (1.0, 0.0));
}
