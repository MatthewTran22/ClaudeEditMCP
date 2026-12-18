//! The face: eyes of one of four kinds, then brows and a mouth that follow from the expression.
//! Drawn in face units: -1 to 1 across the face, y down, 0 in the middle. Blocky and flat on purpose.

use editor_core::{Expression, Eyes, Face};
use tiny_skia::{Color, Pixmap, Transform};

use crate::colour::parse;
use crate::shapes::{bend, fill, line, oval, poly, rrect, stroke};

const WHITE: Color = Color::WHITE;
fn tongue() -> Color {
    Color::from_rgba8(0xf0, 0x6a, 0x7a, 0xff)
}
fn glint() -> Color {
    Color::from_rgba8(0x8d, 0xff, 0xb0, 0xff)
}
fn red() -> Color {
    Color::from_rgba8(0xff, 0x40, 0x40, 0xff)
}
/// How thick the lines of the face are.
const INK: f32 = 0.11;
/// The features are drawn a little larger than the face's size, so that they read when small.
const FACE_SCALE: f32 = 1.4;

pub fn draw_face(pix: &mut Pixmap, face: &Face, expression: Expression, base: Transform) {
    let ts = base.pre_concat(Transform::from_scale(
        face.size / 2.0 * FACE_SCALE,
        face.size / 2.0 * FACE_SCALE,
    ));
    let ink = parse(&face.colour);
    let visor = face.eyes == Eyes::Visor;
    eyes(pix, face.eyes, expression, ink, ts);
    brows(pix, expression, ink, visor, ts);
    mouth(pix, expression, ink, visor, ts);
}

fn x_eye(pix: &mut Pixmap, cx: f32, cy: f32, r: f32, colour: Color, ts: Transform) {
    for path in [
        line(cx - r, cy - r, cx + r, cy + r),
        line(cx - r, cy + r, cx + r, cy - r),
    ]
    .into_iter()
    .flatten()
    {
        stroke(pix, &path, colour, INK, ts);
    }
}

/// A happy eye: a little roof.
fn roof(pix: &mut Pixmap, cx: f32, cy: f32, colour: Color, ts: Transform) {
    if let Some(path) = poly(
        &[
            (cx - 0.13, cy + 0.06),
            (cx, cy - 0.1),
            (cx + 0.13, cy + 0.06),
        ],
        false,
    ) {
        stroke(pix, &path, colour, INK, ts);
    }
}

fn eyes(pix: &mut Pixmap, kind: Eyes, e: Expression, ink: Color, ts: Transform) {
    let glad = matches!(e, Expression::Happy | Expression::Laugh);
    // Wider eyes when scared or shocked, flatter when angry or sad.
    let (grow_x, grow_y) = match e {
        Expression::Scared => (1.35, 1.35),
        Expression::Shocked => (1.7, 1.7),
        Expression::Angry => (1.0, 0.6),
        Expression::Sad => (1.0, 0.85),
        _ => (1.0, 1.0),
    };
    if kind == Eyes::Visor {
        visor(pix, e, ink, ts);
        return;
    }
    for side in [-1.0_f32, 1.0] {
        let (cx, cy) = (side * 0.42, -0.2);
        if e == Expression::Dead {
            x_eye(pix, cx, cy, 0.12, ink, ts);
        } else if glad {
            roof(pix, cx, cy, ink, ts);
        } else {
            match kind {
                Eyes::Dots => {
                    if let Some(p) = oval(cx, cy, 0.27 * grow_x, 0.27 * grow_y) {
                        fill(pix, &p, ink, ts);
                    }
                }
                Eyes::Round => {
                    if let Some(p) = oval(cx, cy, 0.4 * grow_x, 0.4 * grow_y) {
                        fill(pix, &p, WHITE, ts);
                        stroke(pix, &p, ink, 0.06, ts);
                    }
                    // The pupil is a dot, a pin prick when scared, and looks down when sad.
                    let (pr, py) = match e {
                        Expression::Scared | Expression::Shocked => (0.05, 0.0),
                        Expression::Sad => (0.09, 0.06),
                        _ => (0.09, 0.0),
                    };
                    if let Some(p) = oval(cx, cy + py, pr * 2.0, pr * 2.0) {
                        fill(pix, &p, ink, ts);
                    }
                }
                Eyes::Square => {
                    if let Some(p) = rrect(cx, cy, 0.22 * grow_x, 0.3 * grow_y, 0.0) {
                        fill(pix, &p, ink, ts);
                    }
                }
                Eyes::Visor => {}
            }
        }
    }
}

/// One dark bar across the face with a glint in each eye.
fn visor(pix: &mut Pixmap, e: Expression, ink: Color, ts: Transform) {
    if let Some(p) = rrect(0.0, -0.2, 1.7, 0.5, 0.18) {
        fill(pix, &p, ink, ts);
    }
    for side in [-1.0_f32, 1.0] {
        let (cx, cy) = (side * 0.42, -0.2);
        match e {
            Expression::Dead => x_eye(pix, cx, cy, 0.11, red(), ts),
            Expression::Happy | Expression::Laugh => roof(pix, cx, cy, glint(), ts),
            Expression::Angry => {
                // A slanted slit, high on the inside.
                let s = -side;
                if let Some(p) = poly(
                    &[
                        (cx - 0.17, cy - 0.1 * s),
                        (cx + 0.17, cy + 0.1 * s),
                        (cx + 0.17, cy + 0.2 * s + 0.0),
                        (cx - 0.17, cy),
                    ],
                    true,
                ) {
                    fill(pix, &p, red(), ts);
                }
            }
            _ => {
                let size = match e {
                    Expression::Scared => 0.3,
                    Expression::Shocked => 0.36,
                    Expression::Sad => 0.2,
                    _ => 0.22,
                };
                let down = if e == Expression::Sad { 0.06 } else { 0.0 };
                if let Some(p) = rrect(cx, cy + down, size, size, 0.0) {
                    fill(
                        pix,
                        &p,
                        if e == Expression::Scared {
                            WHITE
                        } else {
                            glint()
                        },
                        ts,
                    );
                }
            }
        }
    }
}

fn brows(pix: &mut Pixmap, e: Expression, ink: Color, visor: bool, ts: Transform) {
    // Outer and inner end of the left brow: the right one mirrors it.
    let top = if visor { -0.62 } else { -0.5 };
    let ends = match e {
        Expression::Angry => Some(((-0.7, top - 0.05), (-0.18, top + 0.12))),
        Expression::Sad => Some(((-0.66, top + 0.08), (-0.18, top - 0.1))),
        Expression::Scared => Some(((-0.66, top - 0.02), (-0.2, top - 0.16))),
        Expression::Shocked => Some(((-0.64, top - 0.14), (-0.2, top - 0.14))),
        _ => None,
    };
    let Some((outer, inner)) = ends else { return };
    for side in [-1.0_f32, 1.0] {
        if let Some(p) = line(side * outer.0, outer.1, side * inner.0, inner.1) {
            stroke(pix, &p, ink, INK, ts);
        }
    }
}

fn mouth(pix: &mut Pixmap, e: Expression, ink: Color, visor: bool, ts: Transform) {
    let y = if visor { 0.32 } else { 0.5 };
    match e {
        Expression::Calm => {
            if let Some(p) = line(-0.25, y, 0.25, y) {
                stroke(pix, &p, ink, INK, ts);
            }
        }
        Expression::Happy => {
            if let Some(p) = bend((-0.38, y - 0.1), (0.0, y + 0.45), (0.38, y - 0.1)) {
                stroke(pix, &p, ink, INK, ts);
            }
        }
        Expression::Laugh => {
            if let Some(p) = poly(
                &[
                    (-0.45, y - 0.12),
                    (0.45, y - 0.12),
                    (0.36, y + 0.3),
                    (0.0, y + 0.4),
                    (-0.36, y + 0.3),
                ],
                true,
            ) {
                fill(pix, &p, ink, ts);
            }
            if let Some(p) = oval(0.0, y + 0.3, 0.42, 0.18) {
                fill(pix, &p, tongue(), ts);
            }
        }
        Expression::Scared => {
            if let Some(p) = poly(
                &[
                    (-0.32, y + 0.1),
                    (-0.16, y),
                    (0.0, y + 0.1),
                    (0.16, y),
                    (0.32, y + 0.1),
                ],
                false,
            ) {
                stroke(pix, &p, ink, 0.08, ts);
            }
        }
        Expression::Angry => {
            // Gritted teeth: a white box with two cracks.
            if let Some(p) = rrect(0.0, y + 0.05, 0.62, 0.26, 0.0) {
                fill(pix, &p, WHITE, ts);
                stroke(pix, &p, ink, 0.06, ts);
            }
            for x in [-0.1_f32, 0.1] {
                if let Some(p) = line(x, y - 0.08, x, y + 0.18) {
                    stroke(pix, &p, ink, 0.05, ts);
                }
            }
        }
        Expression::Sad => {
            if let Some(p) = bend((-0.34, y + 0.18), (0.0, y - 0.3), (0.34, y + 0.18)) {
                stroke(pix, &p, ink, INK, ts);
            }
        }
        Expression::Shocked => {
            if let Some(p) = oval(0.0, y + 0.1, 0.34, 0.5) {
                fill(pix, &p, ink, ts);
            }
        }
        Expression::Dead => {
            let mut path = tiny_skia::PathBuilder::new();
            path.move_to(-0.32, y);
            path.cubic_to(-0.12, y - 0.18, 0.12, y + 0.18, 0.32, y);
            if let Some(p) = path.finish() {
                stroke(pix, &p, ink, INK, ts);
            }
        }
    }
}
