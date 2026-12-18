//! Small path builders and the two things every drawing does: fill, and stroke with round ends.
//! Everything is in the units of whoever calls; the `Transform` turns them into pixels.

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

pub fn fill(pix: &mut Pixmap, path: &Path, colour: Color, ts: Transform) {
    let mut paint = Paint::default();
    paint.set_color(colour);
    paint.anti_alias = true;
    pix.fill_path(path, &paint, FillRule::Winding, ts, None);
}

pub fn stroke(pix: &mut Pixmap, path: &Path, colour: Color, width: f32, ts: Transform) {
    let mut paint = Paint::default();
    paint.set_color(colour);
    paint.anti_alias = true;
    let line = Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pix.stroke_path(path, &paint, &line, ts, None);
}

/// A rectangle given by its middle, with corners rounded by `round` (a part of the shorter side's half).
pub fn rrect(cx: f32, cy: f32, w: f32, h: f32, round: f32) -> Option<Path> {
    let (w, h) = (w.abs(), h.abs());
    let (x, y) = (cx - w / 2.0, cy - h / 2.0);
    let r = round.max(0.0).min(w.min(h) / 2.0);
    if r <= 0.0 {
        return PathBuilder::from_rect(Rect::from_xywh(x, y, w, h)?).into();
    }
    // A corner as a cubic: 0.5523 of the radius is the usual stand-in for a quarter circle.
    let k = r * (1.0 - 0.5523);
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x + w - r, y);
    p.cubic_to(x + w - k, y, x + w, y + k, x + w, y + r);
    p.line_to(x + w, y + h - r);
    p.cubic_to(x + w, y + h - k, x + w - k, y + h, x + w - r, y + h);
    p.line_to(x + r, y + h);
    p.cubic_to(x + k, y + h, x, y + h - k, x, y + h - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + k, x + k, y, x + r, y);
    p.close();
    p.finish()
}

pub fn oval(cx: f32, cy: f32, w: f32, h: f32) -> Option<Path> {
    PathBuilder::from_oval(Rect::from_xywh(
        cx - w.abs() / 2.0,
        cy - h.abs() / 2.0,
        w.abs(),
        h.abs(),
    )?)
}

pub fn poly(points: &[(f32, f32)], close: bool) -> Option<Path> {
    let mut p = PathBuilder::new();
    let (first, rest) = points.split_first()?;
    p.move_to(first.0, first.1);
    for (x, y) in rest {
        p.line_to(*x, *y);
    }
    if close {
        p.close();
    }
    p.finish()
}

pub fn line(x1: f32, y1: f32, x2: f32, y2: f32) -> Option<Path> {
    poly(&[(x1, y1), (x2, y2)], false)
}

/// A curve from one point to another, bent towards a third.
pub fn bend(from: (f32, f32), toward: (f32, f32), to: (f32, f32)) -> Option<Path> {
    let mut p = PathBuilder::new();
    p.move_to(from.0, from.1);
    p.quad_to(toward.0, toward.1, to.0, to.1);
    p.finish()
}

/// A drop: round at the bottom, pointed at the top. `(cx, cy)` is the middle of the round part.
pub fn teardrop(cx: f32, cy: f32, r: f32) -> Option<Path> {
    let mut p = PathBuilder::new();
    p.move_to(cx, cy - r * 2.1);
    p.cubic_to(cx + r * 0.4, cy - r * 1.2, cx + r, cy - r * 0.6, cx + r, cy);
    p.cubic_to(cx + r, cy + r * 0.6, cx + r * 0.55, cy + r, cx, cy + r);
    p.cubic_to(cx - r * 0.55, cy + r, cx - r, cy + r * 0.6, cx - r, cy);
    p.cubic_to(
        cx - r,
        cy - r * 0.6,
        cx - r * 0.4,
        cy - r * 1.2,
        cx,
        cy - r * 2.1,
    );
    p.close();
    p.finish()
}

pub fn at(x: f32, y: f32) -> Transform {
    Transform::from_translate(x, y)
}
