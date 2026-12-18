//! Looking at the numbers `layers_at` gives: the same list draws the preview and the export, so a zoom that
//! shows an empty edge, or a fade that never gets to black, would show up in both.

mod common;

use common::*;
use editor_core::apply::By;
use editor_core::captions::captions;
use editor_core::layers::{Layer, LayerKey, layers_at};
use editor_core::*;

fn setup(height_of_footage: u32) -> (Project, Library, ClipId) {
    let (mut project, media) = with_stream(60.0, height_of_footage);
    let library = library_with(media, talk(&[(1.0, 4.0, "hello there")]));
    let clip = project.timelines[0].main[0].id;
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::Cut {
            clip,
            spans: vec![span(10.0, 60.0)],
            why: String::new(),
        },
    );
    (project, library, clip)
}

fn draw(project: &Project, library: &Library, frame: i64) -> Vec<Layer> {
    let t = &project.timelines[0];
    let layout = lay_out(t);
    let caps = captions(project, library, t, &layout);
    layers_at(project, t, &layout, &caps, Frames(frame))
}

fn clip_layer(layers: &[Layer]) -> &Layer {
    layers
        .iter()
        .find(|l| matches!(l.key, LayerKey::Clip(_)))
        .expect("the clip is drawn")
}

/// The picture must cover the whole frame: its edges at or beyond 0 and 1.
fn covers_frame(l: &Layer) -> bool {
    let (left, right) = (l.x - l.width / 2.0, l.x + l.width / 2.0);
    let (top, bottom) = (l.y - l.height / 2.0, l.y + l.height / 2.0);
    left <= 1e-4 && right >= 1.0 - 1e-4 && top <= 1e-4 && bottom >= 1.0 - 1e-4
}

fn add(
    project: &mut Project,
    library: &Library,
    lane: LaneKind,
    what: What,
    clip: ClipId,
    at: f64,
    frames: i64,
) {
    let item = Item {
        id: ItemId(0),
        lane,
        row: 0,
        start: Anchor::Moment {
            clip,
            at: seconds(at),
        },
        end: End::After(Frames(frames)),
        what,
        by_hand: vec![],
        inside: None,
    };
    run(
        project,
        library,
        By::PERSON,
        Command::AddItem {
            timeline: TimelineId(1),
            item,
        },
    );
}

#[test]
fn a_zoom_keeps_the_frame_full_wherever_it_aims() {
    for (x, y) in [(0.5, 0.5), (0.0, 0.0), (1.0, 1.0), (0.05, 0.95), (0.9, 0.2)] {
        for amount in [1.1, 1.5, 2.0, 3.5] {
            for ease in [Ease::Straight, Ease::Soft, Ease::Overshoot] {
                let (mut project, library, clip) = setup(1080);
                add(
                    &mut project,
                    &library,
                    LaneKind::Effects,
                    What::Zoom {
                        amount,
                        x,
                        y,
                        arrive: Frames(30),
                        leave: Frames(30),
                        ease,
                    },
                    clip,
                    2.0,
                    120,
                );
                for frame in (60..=180).step_by(5) {
                    let layers = draw(&project, &library, frame);
                    let l = clip_layer(&layers);
                    assert!(
                        covers_frame(l),
                        "zoom {amount} at ({x},{y}) {ease:?} frame {frame}: {l:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_zoom_grows_to_its_amount_holds_and_goes_back() {
    let (mut project, library, clip) = setup(1080);
    add(
        &mut project,
        &library,
        LaneKind::Effects,
        What::Zoom {
            amount: 1.6,
            x: 0.5,
            y: 0.5,
            arrive: Frames(20),
            leave: Frames(20),
            ease: Ease::Straight,
        },
        clip,
        2.0,
        100,
    );
    let width = |frame| clip_layer(&draw(&project, &library, frame)).width;
    assert!((width(59) - 1.0).abs() < 1e-5, "before it");
    assert!(
        width(60) < 1.05 && width(70) > 1.2 && width(70) < 1.4,
        "pushing in: {} {}",
        width(60),
        width(70)
    );
    assert!((width(90) - 1.6).abs() < 1e-4, "held: {}", width(90));
    assert!(
        (width(159) - 1.0).abs() < 0.05,
        "back at the end: {}",
        width(159)
    );
    assert!((width(160) - 1.0).abs() < 1e-5, "after it");
}

#[test]
fn a_snap_zoom_is_there_on_its_first_frame() {
    let (mut project, library, clip) = setup(1080);
    add(
        &mut project,
        &library,
        LaneKind::Effects,
        What::Zoom {
            amount: 1.8,
            x: 0.3,
            y: 0.4,
            arrive: Frames(0),
            leave: Frames(0),
            ease: Ease::Straight,
        },
        clip,
        2.0,
        30,
    );
    assert!((clip_layer(&draw(&project, &library, 60)).width - 1.8).abs() < 1e-5);
    assert!((clip_layer(&draw(&project, &library, 89)).width - 1.8).abs() < 1e-5);
}

#[test]
fn a_shake_never_shows_an_edge_and_settles() {
    for strength in [0.5, 1.0, 2.0, 4.0] {
        let (mut project, library, clip) = setup(1080);
        add(
            &mut project,
            &library,
            LaneKind::Effects,
            What::Shake { strength },
            clip,
            2.0,
            24,
        );
        for frame in 60..84 {
            let layers = draw(&project, &library, frame);
            let l = clip_layer(&layers);
            assert!(covers_frame(l), "shake {strength} frame {frame}: {l:?}");
        }
    }
}

#[test]
fn fades_reach_nothing_and_everything() {
    let (mut project, library, clip) = setup(1080);
    // The clip is 10 s = 300 frames, with a 15 frame fade in and out.
    let to = ClipChange {
        fade_in: Some(Frames(15)),
        fade_out: Some(Frames(15)),
        ..Default::default()
    };
    run(
        &mut project,
        &library,
        By::PERSON,
        Command::ChangeClips {
            clips: vec![clip],
            to,
        },
    );
    let opacity = |frame| clip_layer(&draw(&project, &library, frame)).opacity;
    assert_eq!(opacity(0), 0.0, "the first frame is black");
    assert!((opacity(15) - 1.0).abs() < 1e-6, "fully in after 15 frames");
    assert!(opacity(7) > 0.3 && opacity(7) < 0.7);
    assert_eq!(opacity(150), 1.0);
    assert!(
        (opacity(284) - 1.0).abs() < 1e-6,
        "still whole 16 frames before the end"
    );
    assert!(opacity(292) > 0.3 && opacity(292) < 0.7);
    assert_eq!(opacity(299), 0.0, "the last frame is black");
}

#[test]
fn text_pops_in_and_fades_out_completely() {
    let (mut project, library, clip) = setup(1080);
    let motion = |kind| Motion {
        kind,
        length: Frames(10),
    };
    let what = What::Text {
        text: "Wait".into(),
        look: TextLook::default(),
        place: Place::default(),
        enter: motion(MotionKind::Pop),
        leave: motion(MotionKind::Fade),
    };
    add(&mut project, &library, LaneKind::Text, what, clip, 2.0, 60);
    let text = |frame| {
        draw(&project, &library, frame)
            .into_iter()
            .find(|l| matches!(l.key, LayerKey::Item(_)))
            .expect("the text is drawn")
    };
    assert_eq!(text(60).opacity, 0.0);
    assert!(text(60).scale < 0.7, "starts small: {}", text(60).scale);
    let settled = text(75);
    assert!(
        (settled.opacity - 1.0).abs() < 1e-6 && (settled.scale - 1.0).abs() < 1e-3,
        "{settled:?}"
    );
    assert!(
        text(119).opacity < 0.05,
        "gone on its last frame: {}",
        text(119).opacity
    );
}

#[test]
fn black_goes_all_the_way_and_comes_back() {
    let (mut project, library, clip) = setup(1080);
    add(
        &mut project,
        &library,
        LaneKind::Effects,
        What::Black {
            arrive: Frames(10),
            leave: Frames(10),
        },
        clip,
        2.0,
        60,
    );
    let black = |frame| {
        draw(&project, &library, frame)
            .into_iter()
            .find(|l| matches!(l.paint, editor_core::layers::Paint::Colour { .. }))
            .map_or(0.0, |l| l.opacity)
    };
    assert_eq!(black(60), 0.0);
    assert!((black(70) - 1.0).abs() < 1e-5 && (black(100) - 1.0).abs() < 1e-5);
    assert!(
        black(119) < 0.01,
        "clear again on the last frame: {}",
        black(119)
    );
}
