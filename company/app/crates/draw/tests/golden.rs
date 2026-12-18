//! Golden fingerprints for every built-in character in every expression at two sizes, the 12 test
//! poses and the ten props, plus checks that do not depend on the exact pixels. To accept new
//! drawings after looking at them: `DRAW_BLESS=1 cargo test -p editor-draw --test golden`.

use std::collections::BTreeMap;

use editor_core::{Expression, Figure, Pose, PropKind};
use editor_draw::samples::{self, Sample};
use editor_draw::{EXPRESSIONS, Pixmap, draw_figure, draw_prop, fingerprint};

const SIZES: [u32; 2] = [64, 256];
const GOLDEN: &str = include_str!("golden.txt");

fn name_of(e: Expression) -> &'static str {
    [
        "calm", "happy", "laugh", "scared", "angry", "sad", "shocked", "dead",
    ][EXPRESSIONS.iter().position(|x| *x == e).unwrap()]
}

/// Every picture this test knows, by name.
fn everything() -> BTreeMap<String, Pixmap> {
    let mut all = BTreeMap::new();
    for like in editor_core::figure::BUILT_IN {
        let figure = Figure::built_in(like, None).unwrap();
        for e in EXPRESSIONS {
            for size in SIZES {
                let pix = draw_figure(&figure, &Pose::resting(e, false), size, size).unwrap();
                all.insert(format!("{like}-{}-{size}", name_of(e)), pix);
            }
        }
    }
    for sample in samples::all() {
        for size in SIZES {
            all.insert(
                format!("pose-{}-{size}", sample.name),
                samples::render(&sample, size).unwrap(),
            );
        }
    }
    for (name, kind) in samples::props() {
        for size in SIZES {
            all.insert(
                format!("prop-{name}-{size}"),
                draw_prop(kind, &Pose::default(), size, size).unwrap(),
            );
        }
    }
    all
}

#[test]
fn the_drawings_are_the_ones_we_looked_at() {
    let now: BTreeMap<String, u64> = everything()
        .iter()
        .map(|(n, p)| (n.clone(), fingerprint(p)))
        .collect();
    if std::env::var("DRAW_BLESS").is_ok() {
        let text: String = now.iter().map(|(n, h)| format!("{n} {h:016x}\n")).collect();
        std::fs::write(
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden.txt"),
            text,
        )
        .unwrap();
        return;
    }
    let kept: BTreeMap<String, u64> = GOLDEN
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(n, h)| (n.to_string(), u64::from_str_radix(h, 16).unwrap()))
        .collect();
    assert_eq!(now.len(), kept.len(), "different number of drawings");
    let changed: Vec<&String> = now
        .iter()
        .filter(|(n, h)| kept.get(*n) != Some(*h))
        .map(|(n, _)| n)
        .collect();
    assert!(changed.is_empty(), "these drawings changed: {changed:?}");
    // 4 characters x 8 faces x 2 sizes, 12 poses x 2, 10 props x 2.
    assert_eq!(now.len(), 4 * 8 * 2 + 12 * 2 + 10 * 2);
}

#[test]
fn the_same_input_gives_the_same_pixels() {
    let figure = Figure::built_in("bot", None).unwrap();
    let pose = samples::stressed(4, 1.0);
    let a = draw_figure(&figure, &pose, 200, 150).unwrap();
    let b = draw_figure(&figure, &pose, 200, 150).unwrap();
    assert_eq!(a.data(), b.data());
}

fn covered(pix: &Pixmap) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = (pix.width(), pix.height());
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    let mut any = false;
    for y in 0..h {
        for x in 0..w {
            if pix.data()[((y * w + x) * 4 + 3) as usize] > 8 {
                any = true;
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
        }
    }
    any.then_some((x0, y0, x1, y1))
}

#[test]
fn every_character_fills_its_box_without_leaving_it() {
    for like in editor_core::figure::BUILT_IN {
        let figure = Figure::built_in(like, None).unwrap();
        let pix = draw_figure(&figure, &Pose::default(), 256, 256).unwrap();
        let (x0, y0, x1, y1) = covered(&pix).unwrap();
        assert!(
            x0 >= 4 && y0 >= 4 && x1 <= 251 && y1 <= 251,
            "{like}: {x0} {y0} {x1} {y1}"
        );
        assert!(
            (x1 - x0).max(y1 - y0) >= 150,
            "{like} is too small: {x0} {y0} {x1} {y1}"
        );
    }
}

#[test]
fn all_eight_faces_look_different_on_every_character() {
    for like in editor_core::figure::BUILT_IN {
        let figure = Figure::built_in(like, None).unwrap();
        let prints: Vec<u64> = EXPRESSIONS
            .iter()
            .map(|e| {
                fingerprint(&draw_figure(&figure, &Pose::resting(*e, false), 128, 128).unwrap())
            })
            .collect();
        let mut sorted = prints.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 8, "{like}: two expressions look the same");
    }
}

#[test]
fn a_pose_changes_the_picture_and_the_body_turns_round_its_middle() {
    let figure = Figure::built_in("block", None).unwrap();
    let rest = draw_figure(&figure, &Pose::default(), 128, 128).unwrap();
    for pose in [
        samples::stressed(1, 1.0),
        Pose {
            turn: 20.0,
            ..Pose::default()
        },
        Pose {
            stretch_y: 0.6,
            ..Pose::default()
        },
    ] {
        assert_ne!(
            fingerprint(&draw_figure(&figure, &pose, 128, 128).unwrap()),
            fingerprint(&rest)
        );
    }
    // Turning all the way round gives the picture back (within the squares' edges): the middle stays.
    let full = draw_figure(
        &figure,
        &Pose {
            turn: 360.0,
            ..Pose::default()
        },
        128,
        128,
    )
    .unwrap();
    assert_eq!(covered(&full), covered(&rest));
}

#[test]
fn flipping_mirrors_the_character() {
    let figure = Figure::built_in("bot", None).unwrap();
    let a = draw_figure(&figure, &Pose::resting(Expression::Angry, false), 64, 64).unwrap();
    let b = draw_figure(&figure, &Pose::resting(Expression::Angry, true), 64, 64).unwrap();
    // The built-in bot is the same left and right, so the flip is the same picture.
    let diff = a
        .data()
        .iter()
        .zip(b.data())
        .filter(|(x, y)| x.abs_diff(**y) > 12)
        .count();
    assert!(diff < 64 * 64 / 4, "{diff}");
    // The block guy's face is level, so it too stays put; an off-centre arm shows the flip.
    let mut lopsided = Figure::built_in("block", None).unwrap();
    lopsided
        .parts
        .retain(|p| !matches!(p.tag, editor_core::PartTag::ArmRight));
    let a = draw_figure(&lopsided, &Pose::default(), 64, 64).unwrap();
    let b = draw_figure(
        &lopsided,
        &Pose {
            flip: true,
            ..Pose::default()
        },
        64,
        64,
    )
    .unwrap();
    assert_ne!(fingerprint(&a), fingerprint(&b));
}

#[test]
fn drops_are_drawn_and_a_faded_drop_is_not() {
    let figure = Figure::built_in("blob", None).unwrap();
    let rest = draw_figure(&figure, &Pose::default(), 128, 128).unwrap();
    let mut with = Pose::default();
    with.drops.push(editor_core::Droplet {
        kind: editor_core::MoveKind::Sweat,
        x: 0.9,
        y: -0.2,
        size: 0.4,
        opacity: 1.0,
    });
    assert_ne!(
        fingerprint(&draw_figure(&figure, &with, 128, 128).unwrap()),
        fingerprint(&rest)
    );
    with.drops[0].opacity = 0.0;
    assert_eq!(
        fingerprint(&draw_figure(&figure, &with, 128, 128).unwrap()),
        fingerprint(&rest)
    );
}

#[test]
fn a_figure_is_drawn_over_a_picture_that_is_already_there() {
    let figure = Figure::built_in("bean", None).unwrap();
    let mut under = Pixmap::new(64, 64).unwrap();
    under.fill(tiny_skia_colour());
    editor_draw::draw_figure_into(&mut under, &figure, &Pose::default());
    // The corner is still the picture; the middle is the character.
    assert_eq!(&under.data()[0..4], &[200, 40, 40, 255]);
    assert_ne!(
        &under.data()[((32 * 64 + 32) * 4) as usize..][..4],
        &[200, 40, 40, 255]
    );
}

fn tiny_skia_colour() -> editor_draw::Color {
    editor_draw::Color::from_rgba8(200, 40, 40, 255)
}

#[test]
fn every_prop_has_a_picture_and_none_leaves_its_box() {
    for (name, kind) in samples::props() {
        let pix = draw_prop(kind, &Pose::default(), 128, 128).unwrap();
        let (x0, y0, x1, y1) = covered(&pix).unwrap_or_else(|| panic!("{name} is empty"));
        assert!(
            x0 >= 2 && y0 >= 2 && x1 <= 125 && y1 <= 125,
            "{name}: {x0} {y0} {x1} {y1}"
        );
    }
    let _ = PropKind::Sweat;
}

#[test]
fn the_three_kinds_of_bubble_are_drawn_with_their_tails() {
    for kind in [
        editor_core::BubbleKind::Talk,
        editor_core::BubbleKind::Think,
        editor_core::BubbleKind::Shout,
    ] {
        let s = Sample {
            name: "b".into(),
            what: samples::What::Bubble(kind, [0.05, 0.05, 0.9, 0.5], (0.25, 0.95)),
        };
        let pix = samples::render(&s, 128).unwrap();
        let (_, _, _, y1) = covered(&pix).unwrap();
        // The tail reaches (nearly) to its tip, well below the body's bottom edge at 0.55.
        assert!(y1 >= (0.85 * 128.0) as u32, "{kind:?}: {y1}");
        // The middle of the body is white, so the words can be read on it.
        let at = ((32 * 128 + 64) * 4) as usize;
        assert_eq!(&pix.data()[at..at + 4], &[255, 255, 255, 255], "{kind:?}");
    }
}

#[test]
fn a_prop_turns_squashes_and_flips_with_its_pose() {
    let rest = draw_prop(PropKind::Exclaim, &Pose::default(), 128, 128).unwrap();
    let turned = draw_prop(
        PropKind::Exclaim,
        &Pose {
            turn: 40.0,
            ..Pose::default()
        },
        128,
        128,
    )
    .unwrap();
    assert_ne!(fingerprint(&turned), fingerprint(&rest));
    // Squashed to half its height, the picture is lower than before.
    let squashed = draw_prop(
        PropKind::Exclaim,
        &Pose {
            stretch_y: 0.5,
            ..Pose::default()
        },
        128,
        128,
    )
    .unwrap();
    let (_, ra, _, rb) = covered(&rest).unwrap();
    let (_, sa, _, sb) = covered(&squashed).unwrap();
    assert!(
        sb - sa < (rb - ra) * 6 / 10,
        "{} against {}",
        sb - sa,
        rb - ra
    );
    // The heart has no mirror twin, so a flip is a different picture.
    let a = draw_prop(PropKind::Question, &Pose::default(), 64, 64).unwrap();
    let b = draw_prop(
        PropKind::Question,
        &Pose {
            flip: true,
            ..Pose::default()
        },
        64,
        64,
    )
    .unwrap();
    assert_ne!(fingerprint(&a), fingerprint(&b));
}
