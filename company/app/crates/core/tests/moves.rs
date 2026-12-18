//! Slice K2: from moves to a pose, frame by frame. Numbers at the start, the middle and the end of each move,
//! loops, strength and speed, and what `layers_at` makes of them for characters, props and pictures.

mod common;

use common::*;
use editor_core::apply::By;
use editor_core::layers::{Layer, LayerKey, Paint, layers_at_in};
use editor_core::pose::{Moved, RAMP, TimedMove, head_box, pose_at};
use editor_core::*;

const FPS: f32 = 30.0;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

fn mv(kind: MoveKind, from: i64, until: i64, strength: f32, speed: f32) -> TimedMove {
    TimedMove {
        kind,
        from,
        until,
        strength,
        speed,
        angle: 0.0,
    }
}

/// A move that has been going on for ever, so there is no easing in or out.
fn steady(kind: MoveKind, strength: f32) -> TimedMove {
    mv(kind, -10_800, 100_000, strength, 1.0)
}

fn at(moves: &[TimedMove], since: i64) -> Moved {
    pose_at(Expression::Scared, false, None, moves, since, FPS, 7)
}

fn blob() -> Figure {
    Figure::built_in("blob", None).unwrap()
}

fn same(a: &Moved, b: &Moved) -> bool {
    near(a.shift.0, b.shift.0)
        && near(a.shift.1, b.shift.1)
        && near(a.pose.turn, b.pose.turn)
        && near(a.pose.stretch_x, b.pose.stretch_x)
        && near(a.pose.stretch_y, b.pose.stretch_y)
        && near(a.pose.head.dy, b.pose.head.dy)
        && near(a.pose.leg_left.turn, b.pose.leg_left.turn)
        && a.pose.drops.len() == b.pose.drops.len()
        && a.pose
            .drops
            .iter()
            .zip(&b.pose.drops)
            .all(|(p, q)| near(p.x, q.x) && near(p.y, q.y) && near(p.opacity, q.opacity))
}

fn at_rest(m: &Moved) -> bool {
    m.shift == (0.0, 0.0)
        && (m.pose.turn % 360.0).abs() < 1e-3
        && m.pose.stretch_x == 1.0
        && m.pose.stretch_y == 1.0
        && m.pose.drops.iter().all(|d| d.opacity == 0.0)
        && m.pose.head == PartPose::default()
        && m.pose.leg_left == PartPose::default()
}

// ---- Each move, at the start, in the middle and at the end ----

#[test]
fn every_move_is_at_rest_on_its_first_and_last_frame() {
    for kind in [
        MoveKind::Shake,
        MoveKind::Bob,
        MoveKind::Waddle,
        MoveKind::Bounce,
        MoveKind::Spin,
        MoveKind::Sweat,
        MoveKind::Tears,
        MoveKind::Steam,
    ] {
        // Frames 10 to 70: the last frame shown is 69.
        let moves = [mv(kind, 10, 70, 1.0, 1.0)];
        assert!(at_rest(&at(&moves, 9)), "{kind:?} before");
        assert!(at_rest(&at(&moves, 10)), "{kind:?} first frame");
        assert!(
            at_rest(&at(&moves, 69)),
            "{kind:?} last frame: {:?}",
            at(&moves, 69)
        );
        assert!(at_rest(&at(&moves, 70)), "{kind:?} after");
        // In the middle something is going on (not for a spin at its start: it is upright at 10).
        let mid = at(&moves, 40);
        assert!(!at_rest(&mid), "{kind:?} mid");
    }
}

#[test]
fn a_move_eases_in_over_six_frames() {
    assert_eq!(RAMP, 6);
    let moves = [mv(MoveKind::Bob, 0, 1000, 1.0, 1.0)];
    // At frame 3 it is half strength; at frame 6 it is full strength (0.25 of the period: the top).
    let wave = (std::f32::consts::TAU * 0.125).sin();
    assert!(near(at(&moves, 3).pose.head.dy, 0.08 * 0.5 * wave));
    assert!(near(at(&moves, 6).pose.head.dy, 0.08));
}

#[test]
fn shake_jumps_24_times_a_second_inside_a_small_box_and_loops_every_half_second() {
    let moves = [steady(MoveKind::Shake, 1.0)];
    let mut seen = std::collections::HashSet::new();
    for f in 0..60 {
        let m = at(&moves, f);
        assert!(m.shift.0.abs() <= 0.05 + 1e-6 && m.shift.1.abs() <= 0.05 + 1e-6);
        assert!(m.pose.turn.abs() <= 2.5 + 1e-6);
        seen.insert(((m.shift.0 * 1e4) as i32, (m.shift.1 * 1e4) as i32));
        // 0.5 s is 15 frames: 12 jumps, the same pattern again.
        assert!(same(&m, &at(&moves, f + 15)), "frame {f}");
    }
    assert!(seen.len() >= 10, "it really moves: {}", seen.len());
    // Stronger is further, at the same ticks.
    let weak = at(&[steady(MoveKind::Shake, 0.5)], 22);
    let strong = at(&[steady(MoveKind::Shake, 1.0)], 22);
    assert!(near(strong.shift.0, weak.shift.0 * 2.0));
    // Twice as fast: the pattern repeats every 7.5 frames; frame 15 at speed 2 is frame 30 at speed 1.
    let fast = pose_at(
        Expression::Calm,
        false,
        None,
        &[mv(MoveKind::Shake, -10_800, 100_000, 1.0, 2.0)],
        15,
        FPS,
        7,
    );
    assert!(same(&fast, &at(&moves, 30)));
}

#[test]
fn bob_lifts_the_head_up_and_down_every_0_8_seconds() {
    let moves = [steady(MoveKind::Bob, 1.0)];
    assert!(near(at(&moves, 0).pose.head.dy, 0.0));
    assert!(
        near(at(&moves, 6).pose.head.dy, 0.08),
        "a quarter of 24 frames: the top"
    );
    assert!(near(at(&moves, 12).pose.head.dy, 0.0));
    assert!(near(at(&moves, 18).pose.head.dy, -0.08));
    assert!(near(at(&moves, 6).shift.1, 0.03));
    assert!(same(&at(&moves, 5), &at(&moves, 29)));
    // Half the strength is half the lift.
    assert!(near(
        at(&[steady(MoveKind::Bob, 0.5)], 6).pose.head.dy,
        0.04
    ));
    // Twice the speed: the top is at frame 3.
    let fast = pose_at(
        Expression::Calm,
        false,
        None,
        &[mv(MoveKind::Bob, -10_800, 100_000, 1.0, 2.0)],
        3,
        FPS,
        7,
    );
    assert!(near(fast.pose.head.dy, 0.08));
}

#[test]
fn waddle_tilts_the_body_swings_legs_and_arms_against_each_other_and_hops_each_step() {
    let moves = [steady(MoveKind::Waddle, 1.0)];
    assert!(at_rest(&at(&moves, 0)));
    // A step is 0.6 s = 18 frames. At frame 5 the wave is sin(2 pi 5/18).
    let wave = (std::f32::consts::TAU * 5.0 / 18.0).sin();
    let m = at(&moves, 5);
    assert!(near(m.pose.turn, 6.0 * wave));
    assert!(near(m.pose.leg_left.turn, 26.0 * wave) && near(m.pose.leg_right.turn, -26.0 * wave));
    assert!(near(m.pose.arm_left.turn, -16.0 * wave) && near(m.pose.arm_right.turn, 16.0 * wave));
    assert!(near(m.shift.1, -0.05 * wave.abs()));
    // Half way through the step the legs cross (0): the body is back upright, and on the ground.
    let mid = at(&moves, 9);
    assert!(mid.pose.leg_left.turn.abs() < 1e-3 && mid.shift.1.abs() < 1e-3);
    assert!(
        same(&at(&moves, 4), &at(&moves, 22)),
        "loops every 18 frames"
    );
    // The mirror half: the legs are the other way round.
    let other = at(&moves, 14);
    assert!(other.pose.leg_left.turn < 0.0 && m.pose.leg_left.turn > 0.0);
}

#[test]
fn bounce_hops_and_squashes_on_landing_and_is_on_the_ground_between() {
    let moves = [steady(MoveKind::Bounce, 1.0)];
    // 0.9 s = 27 frames, the hop takes the first 80% (21.6 frames), the squash the rest.
    assert!(at_rest(&at(&moves, 0)));
    let top = at(&moves, 11);
    assert!(top.shift.1 < -0.49 && top.pose.stretch_y > 1.07, "{top:?}");
    let p = (12.0f32 / 27.0) / 0.8;
    assert!(near(at(&moves, 12).shift.1, -0.5 * 4.0 * p * (1.0 - p)));
    let landing = at(&moves, 24);
    let squash = (((24.0f32 / 27.0) - 0.8) / 0.2 * std::f32::consts::PI).sin();
    assert!(near(landing.pose.stretch_y, 1.0 - 0.22 * squash));
    assert!(near(landing.pose.stretch_x, 1.0 + 0.16 * squash));
    assert_eq!(landing.shift.1, 0.0, "on the ground while it squashes");
    assert!(same(&at(&moves, 3), &at(&moves, 30)));
    // The whole hop is never below the ground.
    assert!((0..27).all(|f| at(&moves, f).shift.1 <= 0.0));
}

#[test]
fn spin_makes_whole_turns_and_ends_upright_on_its_last_frame() {
    // One second: 31 frames from 0, the last shown is 30.
    let one = [mv(MoveKind::Spin, 0, 31, 1.0, 1.0)];
    assert_eq!(at(&one, 0).pose.turn, 0.0);
    assert!(
        near(at(&one, 15).pose.turn, 180.0),
        "half way, eased: {}",
        at(&one, 15).pose.turn
    );
    assert!(
        at(&one, 5).pose.turn < 360.0 / 6.0,
        "eased: it starts slowly"
    );
    assert!(near(at(&one, 30).pose.turn, 360.0));
    assert_eq!(at(&one, 31).pose.turn, 0.0, "after it, upright");
    // Two seconds is two turns, twice the speed makes three (3.3, rounded).
    assert!(near(
        at(&[mv(MoveKind::Spin, 0, 61, 1.0, 1.0)], 60).pose.turn,
        720.0
    ));
    assert!(near(
        at(&[mv(MoveKind::Spin, 0, 61, 1.0, 2.0)], 60).pose.turn,
        1080.0
    ));
    // Never fewer than one turn, however short.
    assert!(near(
        at(&[mv(MoveKind::Spin, 0, 4, 1.0, 1.0)], 3).pose.turn,
        360.0
    ));
    // Always going the same way.
    let turns: Vec<f32> = (0..31).map(|f| at(&one, f).pose.turn).collect();
    assert!(turns.windows(2).all(|w| w[1] >= w[0]));
}

#[test]
fn sweat_drops_fall_and_fade_and_there_are_more_of_them_when_it_is_stronger() {
    let figure = blob();
    let drops = |strength: f32, f: i64| {
        pose_at(
            Expression::Scared,
            false,
            Some(&figure),
            &[steady(MoveKind::Sweat, strength)],
            f,
            FPS,
            3,
        )
        .pose
        .drops
    };
    assert_eq!(drops(0.3, 5).len(), 1);
    assert_eq!(drops(1.0, 5).len(), 3);
    assert_eq!(drops(2.0, 5).len(), 4);
    let [_, head_top, _, head_bottom] = head_box(Some(&figure));
    // The first drop (phase 0 at frame 0) is not there yet, then it appears at the head, and falls.
    let first = |f: i64| drops(1.0, f)[0];
    assert_eq!(first(0).opacity, 0.0);
    assert!(first(3).opacity > 0.0);
    let (a, b, c) = (first(4), first(10), first(20));
    assert!(a.y < b.y && b.y < c.y, "falls, faster and faster");
    assert!(a.y >= head_top && a.y <= head_bottom, "starts at the head");
    assert!(c.opacity < b.opacity, "fades as it falls");
    // A second later it is the same drop again.
    for f in 0..30 {
        for (p, q) in drops(1.0, f).iter().zip(drops(1.0, f + 30).iter()) {
            assert!(
                near(p.x, q.x) && near(p.y, q.y) && near(p.opacity, q.opacity),
                "frame {f}"
            );
        }
    }
    // Drops come out on both sides of the head.
    let xs: Vec<f32> = drops(1.0, 8).iter().map(|d| d.x).collect();
    assert!(xs.iter().any(|x| *x < 0.0) && xs.iter().any(|x| *x > 0.0));
}

#[test]
fn tears_run_down_from_the_eyes_and_steam_rises_from_the_head() {
    let figure = Figure::built_in("bean", None).unwrap();
    let face = figure.face.clone().unwrap();
    let at_figure = |kind, strength, f| {
        pose_at(
            Expression::Sad,
            false,
            Some(&figure),
            &[steady(kind, strength)],
            f,
            FPS,
            3,
        )
        .pose
        .drops
    };
    let tears = at_figure(MoveKind::Tears, 1.0, 8);
    assert_eq!(tears.len(), 2);
    assert!(
        tears[0].x < face.x && tears[1].x > face.x,
        "one from each eye"
    );
    assert!(
        tears
            .iter()
            .all(|d| d.kind == MoveKind::Tears && d.y > face.y)
    );
    assert_eq!(at_figure(MoveKind::Tears, 2.0, 8).len(), 4);
    let (early, late) = (
        at_figure(MoveKind::Tears, 1.0, 4)[0],
        at_figure(MoveKind::Tears, 1.0, 14)[0],
    );
    assert!(late.y > early.y);
    // Steam goes up and grows.
    let (a, b) = (
        at_figure(MoveKind::Steam, 1.0, 4)[0],
        at_figure(MoveKind::Steam, 1.0, 20)[0],
    );
    assert!(b.y < a.y && b.size > a.size && b.kind == MoveKind::Steam);
    assert_eq!(at_figure(MoveKind::Steam, 1.0, 5).len(), 2);
    assert_eq!(at_figure(MoveKind::Steam, 2.0, 5).len(), 3);
}

#[test]
fn drops_stay_inside_the_characters_square_for_every_character_and_move() {
    for like in figure::BUILT_IN {
        let figure = Figure::built_in(like, None).unwrap();
        for kind in [MoveKind::Sweat, MoveKind::Tears, MoveKind::Steam] {
            for strength in [0.5, 1.0, 3.0] {
                for f in 0..120 {
                    let moved = pose_at(
                        Expression::Calm,
                        false,
                        Some(&figure),
                        &[steady(kind, strength)],
                        f,
                        FPS,
                        1,
                    );
                    assert!(moved.pose.drops.len() <= Pose::MOST_DROPS);
                    for d in &moved.pose.drops {
                        assert!(
                            d.x.abs() <= 1.0 && d.y.abs() <= 1.0,
                            "{like} {kind:?} {d:?}"
                        );
                        assert!((0.0..=1.0).contains(&d.opacity));
                    }
                }
            }
        }
    }
}

#[test]
fn strength_zero_does_nothing_and_many_moves_add_up_with_at_most_twelve_drops() {
    assert!(at_rest(&at(&[steady(MoveKind::Waddle, 0.0)], 40)));
    let all = [
        steady(MoveKind::Sweat, 3.0),
        steady(MoveKind::Tears, 3.0),
        steady(MoveKind::Steam, 3.0),
        steady(MoveKind::Waddle, 1.0),
        steady(MoveKind::Bounce, 1.0),
    ];
    let m = at(&all, 40);
    assert_eq!(m.pose.drops.len(), 11, "4 sweat, 4 tears, 3 steam");
    let more = [
        steady(MoveKind::Sweat, 3.0),
        steady(MoveKind::Sweat, 3.0),
        steady(MoveKind::Tears, 3.0),
        steady(MoveKind::Steam, 3.0),
    ];
    assert_eq!(at(&more, 40).pose.drops.len(), 12, "never more than 12");
    let waddle = at(&[steady(MoveKind::Waddle, 1.0)], 40);
    assert!(near(m.pose.leg_left.turn, waddle.pose.leg_left.turn));
}

#[test]
fn a_stressed_character_differs_from_frame_to_frame_and_loops_cleanly_every_second() {
    let figure = blob();
    let stressed = [steady(MoveKind::Shake, 1.0), steady(MoveKind::Sweat, 1.0)];
    let pose = |f| {
        pose_at(
            Expression::Scared,
            false,
            Some(&figure),
            &stressed,
            f,
            FPS,
            11,
        )
    };
    let mut different = 0;
    for f in 0..30 {
        if pose(f) != pose(f + 1) {
            different += 1;
        }
        assert!(
            same(&pose(f), &pose(f + 30)),
            "frame {f} does not come round after a second"
        );
    }
    assert!(
        different >= 28,
        "{different} of 30 frames differ from the next"
    );
    // The same frame asked in any order, any number of times: the same pose (no clock, no random numbers).
    let forward: Vec<Moved> = (0..60).map(pose).collect();
    for f in (0..60).rev() {
        assert_eq!(pose(f), forward[f as usize]);
    }
    // Two different characters (item ids) do not shake together.
    let other = pose_at(
        Expression::Scared,
        false,
        Some(&figure),
        &stressed,
        22,
        FPS,
        12,
    );
    assert_ne!(other.shift, pose(22).shift);
}

// ---- In the layers ----

fn show(project: &Project, library: &Library, frame: i64) -> Vec<Layer> {
    let t = &project.timelines[0];
    let layout = lay_out(t);
    layers_at_in(project, Some(library), t, &layout, &[], Frames(frame))
}

fn put(
    project: &mut Project,
    library: &Library,
    lane: LaneKind,
    what: What,
    from: i64,
    length: i64,
) -> ItemId {
    let item = Item {
        id: ItemId(0),
        lane,
        row: 0,
        start: Anchor::Timeline(Frames(from)),
        end: End::After(Frames(length)),
        what,
        by_hand: vec![],
        inside: None,
    };
    apply(
        project,
        library,
        By::PERSON,
        &Command::AddItem {
            timeline: TimelineId(1),
            item,
        },
    )
    .unwrap()
    .items[0]
}

fn character(project: &mut Project, library: &Library) -> FigureId {
    run(
        project,
        library,
        By::CLAUDE,
        Command::AddFigure { figure: blob() },
    );
    project.figures.last().unwrap().id
}

fn move_of(kind: MoveKind, from: i64, until: Option<i64>) -> Move {
    Move {
        kind,
        from: Anchor::Timeline(Frames(from)),
        until: until.map(|u| Anchor::Timeline(Frames(u))),
        strength: 1.0,
        speed: 1.0,
        angle: 0.0,
    }
}

fn a_character(figure: FigureId, moves: Vec<Move>, path: Vec<Key>) -> What {
    What::Character {
        figure,
        place: Place {
            x: 0.5,
            y: 0.6,
            width: 0.3,
            ..Place::default()
        },
        flip: false,
        face: Expression::Scared,
        faces: vec![],
        moves,
        path,
        say: None,
        enter: Motion::default(),
        leave: Motion::default(),
    }
}

fn the(layers: &[Layer], key: LayerKey) -> &Layer {
    layers
        .iter()
        .find(|l| l.key == key)
        .unwrap_or_else(|| panic!("no {key:?}"))
}

#[test]
fn a_characters_moves_run_between_their_anchors_and_show_in_its_layer() {
    let (mut project, _) = with_stream(60.0, 1080);
    let library = Library::default();
    let figure = character(&mut project, &library);
    // The item shows from frame 30 to 150; shake from 60 until 90, sweat from 60 to the end.
    let moves = vec![
        move_of(MoveKind::Shake, 60, Some(90)),
        move_of(MoveKind::Sweat, 60, None),
    ];
    let id = put(
        &mut project,
        &library,
        LaneKind::Overlay,
        a_character(figure, moves, vec![]),
        30,
        120,
    );
    let drops = |f| match &the(&show(&project, &library, f), LayerKey::Item(id)).paint {
        Paint::Figure { pose, .. } => pose.drops.len(),
        other => panic!("{other:?}"),
    };
    assert_eq!(drops(45), 0, "before the moves");
    assert_eq!(drops(75), 3);
    let shown = |f| match &the(&show(&project, &library, f), LayerKey::Item(id)).paint {
        Paint::Figure { pose, .. } => pose.drops.iter().any(|d| d.opacity > 0.0),
        other => panic!("{other:?}"),
    };
    assert!(shown(100) && !shown(149), "the last frame is at rest");
    // The box shakes only from 60 to 90.
    let x = |f| the(&show(&project, &library, f), LayerKey::Item(id)).x;
    assert_eq!(x(45), 0.5);
    assert!((60..90).any(|f| (x(f) - 0.5).abs() > 1e-4));
    assert!(
        (60..90).all(|f| (x(f) - 0.5).abs() <= 0.05 * 0.3 / 2.0 + 1e-6),
        "inside the shake"
    );
    assert_eq!(x(90), 0.5);
    assert_eq!(x(120), 0.5);
}

#[test]
fn a_walk_across_the_frame_with_a_waddle_reaches_its_end_exactly() {
    let (mut project, _) = with_stream(60.0, 1080);
    let library = Library::default();
    let figure = character(&mut project, &library);
    let key = |at, x| Key {
        at: Frames(at),
        x,
        y: 0.8,
        size: 0.25,
        turn: 0.0,
    };
    let path = vec![key(0, -0.1), key(90, 1.1)];
    let id = put(
        &mut project,
        &library,
        LaneKind::Overlay,
        a_character(figure, vec![move_of(MoveKind::Waddle, 0, None)], path),
        0,
        91,
    );
    let at = |f| the(&show(&project, &library, f), LayerKey::Item(id)).clone();
    assert_eq!(at(0).x, -0.1);
    assert!((at(45).x - 0.5).abs() < 1e-5, "half way at half time");
    // Frame 90 is the last frame: on its mark and upright.
    let last = at(90);
    assert!((last.x - 1.1).abs() < 1e-5, "{}", last.x);
    let Paint::Figure { pose, .. } = &last.paint else {
        panic!()
    };
    assert_eq!(pose.turn, 0.0);
    // On the way, the legs swing.
    let Paint::Figure { pose, .. } = at(20).paint else {
        panic!()
    };
    assert!(pose.leg_left.turn != 0.0 && pose.leg_right.turn == -pose.leg_left.turn);
}

#[test]
fn a_prop_can_shake_and_a_speed_is_kept_in_the_saved_move() {
    let (mut project, _) = with_stream(60.0, 1080);
    let library = Library::default();
    let what = What::Prop {
        kind: PropKind::Sweat,
        place: Place {
            x: 0.2,
            y: 0.2,
            width: 0.1,
            ..Place::default()
        },
        moves: vec![Move {
            speed: 2.0,
            ..move_of(MoveKind::Shake, 0, None)
        }],
        enter: Motion::default(),
        leave: Motion::default(),
    };
    let id = put(&mut project, &library, LaneKind::Overlay, what, 0, 60);
    assert!(
        (5..40)
            .any(|f| (the(&show(&project, &library, f), LayerKey::Item(id)).x - 0.2).abs() > 1e-5)
    );
    let json = serde_json::to_string(&project).unwrap();
    assert_eq!(serde_json::from_str::<Project>(&json).unwrap(), project);
    // A speed out of range is refused; a saved move with no speed reads as 1.
    let bad = What::Prop {
        kind: PropKind::Heart,
        place: Place::default(),
        moves: vec![Move {
            speed: 9.0,
            ..move_of(MoveKind::Bob, 0, None)
        }],
        enter: Motion::default(),
        leave: Motion::default(),
    };
    let item = Item {
        id: ItemId(0),
        lane: LaneKind::Overlay,
        row: 0,
        start: Anchor::Timeline(Frames(0)),
        end: End::After(Frames(30)),
        what: bad,
        by_hand: vec![],
        inside: None,
    };
    let error = apply(
        &mut project,
        &library,
        By::PERSON,
        &Command::AddItem {
            timeline: TimelineId(1),
            item,
        },
    )
    .unwrap_err();
    assert_eq!(error.code, "bad_speed");
    let old: Move =
        serde_json::from_str(r#"{"kind":"Bob","from":{"Timeline":0},"until":null,"strength":1.0}"#)
            .unwrap();
    assert_eq!(old.speed, 1.0);
}

fn a_picture(media: MediaId, moves: Vec<Move>, face: Option<(Face, Expression)>) -> What {
    What::Picture {
        media,
        from: Ticks::ZERO,
        place: Place {
            x: 0.7,
            y: 0.5,
            width: 0.3,
            ..Place::default()
        },
        crop: Crop::default(),
        volume: 0,
        enter: Motion::default(),
        leave: Motion::default(),
        moves,
        path: vec![],
        face,
    }
}

fn googly() -> Face {
    Face {
        x: 0.0,
        y: -0.2,
        size: 0.8,
        eyes: Eyes::Round,
        colour: "#111111".into(),
    }
}

#[test]
fn a_picture_the_person_brought_moves_sweats_and_gets_a_face_like_a_character() {
    let (mut project, media) = with_stream(60.0, 1080);
    let library = Library::default();
    // A plain picture has no extra layer at all.
    let plain = put(
        &mut project,
        &library,
        LaneKind::Overlay,
        a_picture(media, vec![], None),
        0,
        90,
    );
    let layers = show(&project, &library, 40);
    assert!(!layers.iter().any(|l| matches!(l.key, LayerKey::Decor(_))));
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::RemoveItems { items: vec![plain] },
    );
    // Spin, shake and sweat with a scared face.
    let moves = vec![
        move_of(MoveKind::Spin, 0, Some(31)),
        move_of(MoveKind::Shake, 0, None),
        move_of(MoveKind::Sweat, 0, None),
    ];
    let id = put(
        &mut project,
        &library,
        LaneKind::Overlay,
        a_picture(media, moves, Some((googly(), Expression::Scared))),
        0,
        90,
    );
    let base = the(&show(&project, &library, 0), LayerKey::Item(id)).clone();
    assert_eq!(base.turn, 0.0);
    // Half way through the spin the picture itself is turned half round; the face and drops lie on it.
    let layers = show(&project, &library, 15);
    let pic = the(&layers, LayerKey::Item(id));
    assert!(pic.turn > 170.0 && pic.turn < 190.0, "{}", pic.turn);
    assert!(
        matches!(pic.paint, Paint::Video { .. }),
        "still the person's picture"
    );
    let decor = the(&layers, LayerKey::Decor(id));
    assert_eq!(
        (decor.x, decor.y, decor.width, decor.height, decor.turn),
        (pic.x, pic.y, pic.width, pic.height, pic.turn)
    );
    let Paint::Decor { face, pose } = &decor.paint else {
        panic!()
    };
    assert_eq!(face.as_ref().unwrap().eyes, Eyes::Round);
    assert_eq!(pose.expression, Expression::Scared);
    assert_eq!(
        (pose.turn, pose.stretch_x, pose.stretch_y),
        (0.0, 1.0, 1.0),
        "the picture's own layer carries these"
    );
    assert_eq!(pose.drops.len(), 3);
    // The decor comes after the picture, so it is on top.
    let place = |key| layers.iter().position(|l| l.key == key).unwrap();
    assert!(place(LayerKey::Decor(id)) > place(LayerKey::Item(id)));
    // After the spin it is upright again.
    assert!(
        the(&show(&project, &library, 40), LayerKey::Item(id))
            .turn
            .abs()
            < 3.0
    );
}

#[test]
fn a_picture_with_only_a_face_gets_it_at_once_and_a_bounce_squashes_the_picture() {
    let (mut project, media) = with_stream(60.0, 1080);
    let library = Library::default();
    let id = put(
        &mut project,
        &library,
        LaneKind::Overlay,
        a_picture(
            media,
            vec![move_of(MoveKind::Bounce, 0, None)],
            Some((googly(), Expression::Happy)),
        ),
        0,
        90,
    );
    let layers = show(&project, &library, 0);
    let Paint::Decor { face, .. } = &the(&layers, LayerKey::Decor(id)).paint else {
        panic!()
    };
    assert!(face.is_some());
    let rest = the(&layers, LayerKey::Item(id)).clone();
    // On the ground, squashing: wider and lower than at rest.
    let squash = the(&show(&project, &library, 24), LayerKey::Item(id)).clone();
    assert!(squash.width > rest.width && squash.height < rest.height);
    // In the air: higher.
    let up = the(&show(&project, &library, 11), LayerKey::Item(id)).clone();
    assert!(up.y < rest.y);
}

#[test]
fn a_speech_bubble_has_a_shape_with_a_tail_to_the_head_and_words_inside_it() {
    let (mut project, _) = with_stream(60.0, 1080);
    let library = Library::default();
    let figure = character(&mut project, &library);
    let words = |text: &str| {
        let mut what = a_character(figure, vec![], vec![]);
        if let What::Character { say, .. } = &mut what {
            *say = Some(Bubble {
                text: text.into(),
                from: Anchor::Timeline(Frames(0)),
                length: Frames(60),
                kind: BubbleKind::Shout,
            });
        }
        what
    };
    let short = put(
        &mut project,
        &library,
        LaneKind::Overlay,
        words("no way"),
        0,
        60,
    );
    let layers = show(&project, &library, 10);
    let character = the(&layers, LayerKey::Item(short)).clone();
    let shape = the(&layers, LayerKey::Bubble(short));
    let text = the(&layers, LayerKey::BubbleText(short));
    let Paint::Bubble { kind, body, tip } = &shape.paint else {
        panic!()
    };
    assert_eq!(*kind, BubbleKind::Shout);
    // Everything is inside the frame and inside the picture of the shape.
    let (l, t) = (shape.x - shape.width / 2.0, shape.y - shape.height / 2.0);
    assert!(l >= 0.0 && t >= 0.0 && l + shape.width <= 1.0 && t + shape.height <= 1.0);
    assert!(
        body[0] >= 0.0
            && body[1] >= 0.0
            && body[0] + body[2] <= 1.0 + 1e-5
            && body[1] + body[3] <= 1.0 + 1e-5
    );
    assert!((0.0..=1.0).contains(&tip.0) && (0.0..=1.0).contains(&tip.1));
    // The words are in the middle of the body, and the body is above the character.
    let centre = (
        l + (body[0] + body[2] / 2.0) * shape.width,
        t + (body[1] + body[3] / 2.0) * shape.height,
    );
    assert!((centre.0 - text.x).abs() < 1e-5 && (centre.1 - text.y).abs() < 1e-5);
    assert!(centre.1 < character.y - character.height / 2.0);
    // The tail ends on the head (just above the middle of the character), the words have no background.
    let tail = (l + tip.0 * shape.width, t + tip.1 * shape.height);
    assert!(
        (tail.0 - character.x).abs() < 1e-5
            && tail.1 < character.y
            && tail.1 > character.y - character.height / 2.0
    );
    assert!(matches!(&text.paint, Paint::Text { look, .. } if look.background.is_none()));
    // Longer words make a bigger shape, at most 0.38 of the frame wide for the words.
    let long = put(
        &mut project,
        &library,
        LaneKind::Overlay,
        words("it deleted the whole database and then it said sorry and then it did it again"),
        0,
        60,
    );
    let layers = show(&project, &library, 10);
    let big = the(&layers, LayerKey::Bubble(long));
    assert!(big.height > shape.height, "more lines");
    let Paint::Bubble { body: big_body, .. } = &big.paint else {
        panic!()
    };
    assert!(big_body[2] * big.width <= 0.38 + 0.05 + 1e-4);
}
