//! A character: its flat parts, then its face, in the pose of one frame.

use editor_core::{Expression, Figure, FigurePart, FigureShape, PartPose, PartTag, Pose};
use tiny_skia::{Path, Pixmap, Transform};

use crate::colour::parse;
use crate::droplets::draw_droplets;
use crate::face::draw_face;
use crate::shapes::{fill, line, oval, poly, rrect, stroke};

/// How much of the box a character fills.
const FILL: f32 = 0.9;
/// The thick line round parts that have none of their own, when the figure names none.
const NO_OUTLINE: f32 = 0.0;

/// Where a figure's drawing lies in its own units: left, top, right, bottom. Poses never change it,
/// so a character keeps its size and place in the box while it shakes or waddles.
pub fn bounds(figure: &Figure) -> [f32; 4] {
    let mut b = [-1.0_f32, -1.0, 1.0, 1.0];
    let mut take = |x: f32, y: f32, grow: f32| {
        b[0] = b[0].min(x - grow);
        b[1] = b[1].min(y - grow);
        b[2] = b[2].max(x + grow);
        b[3] = b[3].max(y + grow);
    };
    for part in &figure.parts {
        let half = part.width.max(LIMB) / 2.0 + EDGE + RIM;
        match &part.shape {
            FigureShape::Rect { x, y, w, h, .. } => {
                take(x - w.abs() / 2.0, y - h.abs() / 2.0, half);
                take(x + w.abs() / 2.0, y + h.abs() / 2.0, half);
            }
            FigureShape::Ellipse { x, y, w, h } => {
                take(x - w.abs() / 2.0, y - h.abs() / 2.0, half);
                take(x + w.abs() / 2.0, y + h.abs() / 2.0, half);
            }
            FigureShape::Poly(points) => points.iter().for_each(|(x, y)| take(*x, *y, half)),
            FigureShape::Line { x1, y1, x2, y2 } => {
                take(*x1, *y1, half);
                take(*x2, *y2, half);
            }
        }
    }
    if let Some(face) = &figure.face {
        take(face.x - face.size / 2.0, face.y - face.size / 2.0, 0.0);
        take(face.x + face.size / 2.0, face.y + face.size / 2.0, 0.0);
    }
    // The character's own square is always in view, so drops placed inside it are never cut off.
    [b[0].min(-1.0), b[1].min(-1.0), b[2].max(1.0), b[3].max(1.0)]
}

/// Units to pixels for a box of `width` by `height`: the figure's own bounds are fitted and centred,
/// the same for every pose.
pub fn fit(figure: &Figure, width: u32, height: u32) -> Transform {
    let [l, t, r, b] = bounds(figure);
    let scale = (width.min(height) as f32 * FILL) / (r - l).max(b - t).max(0.01);
    Transform::from_translate(width as f32 / 2.0, height as f32 / 2.0)
        .pre_concat(Transform::from_scale(scale, scale))
        .pre_concat(Transform::from_translate(-(l + r) / 2.0, -(t + b) / 2.0))
}

/// Where the whole body is turned and squashed: round the middle of the figure's bounds.
fn body_transform(figure: &Figure, pose: &Pose, base: Transform) -> Transform {
    let [l, t, r, b] = bounds(figure);
    let (cx, cy) = ((l + r) / 2.0, (t + b) / 2.0);
    let flip = if pose.flip { -1.0 } else { 1.0 };
    base.pre_concat(Transform::from_translate(cx, cy))
        .pre_concat(Transform::from_rotate(pose.turn))
        .pre_concat(Transform::from_scale(
            flip * pose.stretch_x.max(0.05),
            pose.stretch_y.max(0.05),
        ))
        .pre_concat(Transform::from_translate(-cx, -cy))
}

/// The middle a part turns round. A line turns round its first end (the shoulder or the hip); the
/// rest round their own middle.
fn pivot(shape: &FigureShape) -> (f32, f32) {
    match shape {
        FigureShape::Rect { x, y, .. } | FigureShape::Ellipse { x, y, .. } => (*x, *y),
        FigureShape::Line { x1, y1, .. } => (*x1, *y1),
        FigureShape::Poly(points) => {
            let n = points.len().max(1) as f32;
            (
                points.iter().map(|p| p.0).sum::<f32>() / n,
                points.iter().map(|p| p.1).sum::<f32>() / n,
            )
        }
    }
}

fn moved(ts: Transform, pose: PartPose, pivot: (f32, f32)) -> Transform {
    ts.pre_concat(Transform::from_translate(pose.dx, pose.dy))
        .pre_concat(Transform::from_translate(pivot.0, pivot.1))
        .pre_concat(Transform::from_rotate(pose.turn))
        .pre_concat(Transform::from_translate(-pivot.0, -pivot.1))
}

fn shape_path(shape: &FigureShape) -> Option<Path> {
    match shape {
        FigureShape::Rect { x, y, w, h, round } => rrect(*x, *y, *w, *h, *round),
        FigureShape::Ellipse { x, y, w, h } => oval(*x, *y, *w, *h),
        FigureShape::Poly(points) => poly(points, true),
        FigureShape::Line { x1, y1, x2, y2 } => line(*x1, *y1, *x2, *y2),
    }
}

/// The same shape made `by` bigger all round, for rectangles and ovals; None for the other shapes.
fn grown(shape: &FigureShape, by: f32) -> Option<Path> {
    match shape {
        FigureShape::Rect { x, y, w, h, round } => {
            rrect(*x, *y, w.abs() + by, h.abs() + by, round + by / 2.0)
        }
        FigureShape::Ellipse { x, y, w, h } => oval(*x, *y, w.abs() + by, h.abs() + by),
        _ => None,
    }
}

/// The light rim round every part, so that a dark outline or a dark limb still shows on a dark picture.
const RIM: f32 = 0.035;
/// The dark edge round a thick line.
const EDGE: f32 = 0.04;
/// The least width of an arm or a leg: thick enough to see at 64 px.
const LIMB: f32 = 0.16;

fn rim_colour() -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(0xf4, 0xf4, 0xf4, 0xff)
}

fn is_limb(tag: PartTag) -> bool {
    matches!(
        tag,
        PartTag::ArmLeft | PartTag::ArmRight | PartTag::LegLeft | PartTag::LegRight
    )
}

fn draw_part(pix: &mut Pixmap, figure: &Figure, part: &FigurePart, pose: &Pose, body: Transform) {
    let Some(path) = shape_path(&part.shape) else {
        return;
    };
    let ts = moved(body, pose.part(part.tag), pivot(&part.shape));
    let outline = figure.outline.as_deref().map(parse);
    // A figure with no outline of its own gets no rim either: the person asked for plain shapes.
    let framed = outline.is_some();
    // A rectangle or oval gets its outline as a slightly larger dark shape underneath: a fill costs a
    // fraction of a stroke, and a character has many of them.
    if let (None, Some(colour), true) = (
        &part.line,
        outline,
        part.fill.is_some() && part.width > NO_OUTLINE,
    ) && let Some(big) = grown(&part.shape, part.width + 2.0 * RIM)
        && let Some(edge) = grown(&part.shape, part.width)
    {
        fill(pix, &big, rim_colour(), ts);
        fill(pix, &edge, colour, ts);
    }
    if let (Some(line_colour), Some(edge_colour)) = (&part.line, outline)
        && part.fill.is_none()
    {
        // A stick: a rim, a dark edge, then its own colour, and thick enough to see when small.
        let w = if is_limb(part.tag) {
            part.width.max(LIMB)
        } else {
            part.width
        };
        stroke(pix, &path, rim_colour(), w + 2.0 * (EDGE + RIM), ts);
        stroke(pix, &path, edge_colour, w + 2.0 * EDGE, ts);
        stroke(pix, &path, parse(line_colour), w, ts);
        return;
    }
    if framed && part.fill.is_some() && grown(&part.shape, 0.0).is_none() {
        // A polygon: its rim is a wide stroke under it.
        stroke(pix, &path, rim_colour(), part.width + 2.0 * RIM, ts);
    }
    if let Some(colour) = &part.fill {
        fill(pix, &path, parse(colour), ts);
    }
    match (&part.line, outline) {
        (Some(colour), _) => stroke(pix, &path, parse(colour), part.width, ts),
        (None, Some(colour))
            if part.fill.is_some()
                && part.width > NO_OUTLINE
                && grown(&part.shape, 0.0).is_none() =>
        {
            stroke(pix, &path, colour, part.width, ts)
        }
        _ => {}
    }
}

/// Draw a character in a pose onto pixels that are already there: for a character that is a picture,
/// the page draws the picture first and the shapes go on top.
pub fn draw_figure_into(pix: &mut Pixmap, figure: &Figure, pose: &Pose) {
    let (w, h) = (pix.width(), pix.height());
    let base = fit(figure, w, h);
    let body = body_transform(figure, pose, base);
    for part in &figure.parts {
        draw_part(pix, figure, part, pose, body);
    }
    if let Some(face) = &figure.face {
        // The face goes with the head, or with the body when the figure has no head part.
        let has_head = figure.parts.iter().any(|p| p.tag == PartTag::Head);
        let on = if has_head { pose.head } else { pose.body };
        let ts = body
            .pre_concat(Transform::from_translate(face.x + on.dx, face.y + on.dy))
            .pre_concat(Transform::from_rotate(on.turn));
        draw_face(pix, face, pose.expression, ts);
    }
    draw_droplets(pix, &pose.drops, base);
}

/// A transparent picture of `width` by `height` pixels with the character in it.
pub fn draw_figure(figure: &Figure, pose: &Pose, width: u32, height: u32) -> Option<Pixmap> {
    let mut pix = Pixmap::new(width, height)?;
    draw_figure_into(&mut pix, figure, pose);
    Some(pix)
}

/// All eight expressions, in the order the face buttons show them.
pub const EXPRESSIONS: [Expression; 8] = [
    Expression::Calm,
    Expression::Happy,
    Expression::Laugh,
    Expression::Scared,
    Expression::Angry,
    Expression::Sad,
    Expression::Shocked,
    Expression::Dead,
];
