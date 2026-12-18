//! `draw_layer`: the one call the export and the page both make for a layer's paint.

use editor_core::layers::Paint;
use editor_core::{BubbleKind, Expression, Face, Eyes, Figure, Pose, PropKind};
use editor_draw::{Pixmap, bubble_line, draw_figure, draw_layer, fingerprint, straight_rgba};

fn blob() -> Figure {
    Figure::built_in("blob", None).unwrap()
}

fn drawn(pix: &Pixmap) -> usize {
    pix.data().as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count()
}

#[test]
fn a_figure_is_the_same_picture_as_draw_figure() {
    let figure = blob();
    let pose = Pose::resting(Expression::Scared, false);
    let paint = Paint::Figure {
        figure: figure.id,
        pose: pose.clone(),
    };
    let via = draw_layer(&paint, std::slice::from_ref(&figure), 128, 128, None).unwrap();
    let direct = draw_figure(&figure, &pose, 128, 128).unwrap();
    assert_eq!(fingerprint(&via), fingerprint(&direct));
    // A character that is not in the list is not drawn.
    assert!(draw_layer(&paint, &[], 128, 128, None).is_none());
}

#[test]
fn a_picture_under_a_character_stays_and_the_character_goes_on_top() {
    let figure = blob();
    let mut under = Pixmap::new(64, 64).unwrap();
    under.fill(editor_draw::Color::from_rgba8(0, 0, 255, 255));
    let paint = Paint::Figure {
        figure: figure.id,
        pose: Pose::resting(Expression::Calm, false),
    };
    let pix = draw_layer(&paint, &[figure], 64, 64, Some(&under)).unwrap();
    // The corner is still the picture; the middle has the character.
    assert_eq!(&pix.data()[..4], &[0, 0, 255, 255]);
    let middle = (32 * 64 + 32) * 4;
    assert_ne!(&pix.data()[middle..middle + 4], &[0, 0, 255, 255]);
}

#[test]
fn props_bubbles_and_decor_are_drawn_and_other_paint_is_not() {
    let rest = Pose::resting(Expression::Calm, false);
    let prop = draw_layer(
        &Paint::Prop {
            kind: PropKind::Exclaim,
            pose: rest.clone(),
        },
        &[],
        96,
        96,
        None,
    )
    .unwrap();
    assert!(drawn(&prop) > 100);
    let bubble = draw_layer(
        &Paint::Bubble {
            kind: BubbleKind::Talk,
            body: [0.05, 0.05, 0.9, 0.6],
            tip: (0.5, 0.95),
        },
        &[],
        200,
        120,
        None,
    )
    .unwrap();
    assert!(drawn(&bubble) > 1000);
    let face = Face {
        x: 0.0,
        y: 0.0,
        size: 0.5,
        eyes: Eyes::Round,
        colour: "#222222".into(),
    };
    let decor = draw_layer(
        &Paint::Decor {
            face: Some(face),
            pose: Pose::resting(Expression::Scared, false),
        },
        &[],
        128,
        128,
        None,
    )
    .unwrap();
    assert!(drawn(&decor) > 50);
    assert!(
        draw_layer(
            &Paint::Colour {
                colour: "#ffffff".into()
            },
            &[],
            8,
            8,
            None
        )
        .is_none()
    );
}

#[test]
fn straight_alpha_undoes_the_multiplying_and_the_bubble_line_follows_the_size() {
    let mut pix = Pixmap::new(1, 1).unwrap();
    // Half see-through orange, as tiny-skia keeps it: colours multiplied by the see-through.
    pix.data_mut().copy_from_slice(&[100, 50, 0, 128]);
    let straight = straight_rgba(&pix);
    assert_eq!(straight[3], 128);
    assert!((i32::from(straight[0]) - 199).abs() <= 1 && (i32::from(straight[1]) - 99).abs() <= 1);
    assert_eq!(straight_rgba(&Pixmap::new(1, 1).unwrap()), vec![0, 0, 0, 0]);
    assert!(bubble_line(1000) > bubble_line(100) && bubble_line(10) >= 2.0);
}
