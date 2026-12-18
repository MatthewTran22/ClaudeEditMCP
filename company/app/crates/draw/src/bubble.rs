//! The shape behind a speech bubble's words: white with a dark edge. Talk is a rounded box with a
//! pointed tail, Think a cloud with a trail of small bubbles, Shout a jagged burst with a sharp tail.
//! Everything is in pixels of the picture: the body box and the point the tail ends at.

use editor_core::BubbleKind;
use tiny_skia::{Color, Path, PathBuilder, Pixmap};

use crate::shapes::{fill, oval, poly, rrect, stroke};

fn edge() -> Color {
    Color::from_rgba8(0x1a, 0x1a, 0x1a, 0xff)
}

/// 16 steps round a circle, fixed numbers so the shape is the same on every machine.
#[allow(clippy::approx_constant)]
const RING: [(f32, f32); 16] = [
    (1.0, 0.0),
    (0.9239, 0.3827),
    (0.7071, 0.7071),
    (0.3827, 0.9239),
    (0.0, 1.0),
    (-0.3827, 0.9239),
    (-0.7071, 0.7071),
    (-0.9239, 0.3827),
    (-1.0, 0.0),
    (-0.9239, -0.3827),
    (-0.7071, -0.7071),
    (-0.3827, -0.9239),
    (0.0, -1.0),
    (0.3827, -0.9239),
    (0.7071, -0.7071),
    (0.9239, -0.3827),
];

/// A bubble picture of `width` by `height`. `body` is `[left, top, width, height]` of the part that holds
/// the words; `tip` is where the tail points (the character's mouth). `line_width` is the line width in pixels.
pub fn draw_bubble(
    kind: BubbleKind,
    width: u32,
    height: u32,
    body: [f32; 4],
    tip: (f32, f32),
    line_width: f32,
) -> Option<Pixmap> {
    let mut pix = Pixmap::new(width, height)?;
    let [bx, by, bw, bh] = body;
    let (cx, cy) = (bx + bw / 2.0, by + bh / 2.0);
    let shapes: Vec<Path> = match kind {
        BubbleKind::Talk => vec![
            rrect(cx, cy, bw, bh, bh.min(bw) * 0.3),
            tail(body, tip, bh.min(bw) * 0.22),
        ]
        .into_iter()
        .flatten()
        .collect(),
        BubbleKind::Shout => {
            let mut points = Vec::new();
            for (i, (c, s)) in RING.iter().enumerate() {
                let k = if i % 2 == 0 { 1.0 } else { 0.78 };
                points.push((cx + c * bw / 2.0 * k * 1.08, cy + s * bh / 2.0 * k * 1.12));
            }
            vec![poly(&points, true), tail(body, tip, bh.min(bw) * 0.2)]
                .into_iter()
                .flatten()
                .collect()
        }
        BubbleKind::Think => {
            // Round lumps round an oval, then a trail of two small bubbles toward the tip.
            let mut all = vec![oval(cx, cy, bw * 0.86, bh * 0.8)];
            let r = bh.min(bw) * 0.22;
            for (i, (c, s)) in RING.iter().enumerate() {
                if i % 2 == 0 {
                    all.push(oval(
                        cx + c * bw * 0.4,
                        cy + s * bh * 0.38,
                        r * 2.0,
                        r * 2.0,
                    ));
                }
            }
            for (t, k) in [(0.5, 0.5), (0.9, 0.3)] {
                let (x, y) = (
                    cx + (tip.0 - cx) * (0.35 + t * 0.6),
                    cy + (tip.1 - cy) * (0.35 + t * 0.6),
                );
                all.push(oval(x, y, r * 2.0 * k * 1.6, r * 2.0 * k * 1.6));
            }
            all.into_iter().flatten().collect()
        }
    };
    // Edge first and thick, then the white over it: the lines between the parts disappear.
    let id = tiny_skia::Transform::identity();
    for p in &shapes {
        stroke(&mut pix, p, edge(), line_width * 2.0, id);
    }
    for p in &shapes {
        fill(&mut pix, p, Color::WHITE, id);
    }
    Some(pix)
}

/// A triangle from the nearest side of the body to the tip.
fn tail(body: [f32; 4], tip: (f32, f32), base: f32) -> Option<Path> {
    let [bx, by, bw, bh] = body;
    let (cx, cy) = (bx + bw / 2.0, by + bh / 2.0);
    let (dx, dy) = ((tip.0 - cx) / bw.max(1.0), (tip.1 - cy) / bh.max(1.0));
    let inset = base * 1.4;
    let mut p = PathBuilder::new();
    if dy.abs() >= dx.abs() {
        let x = tip.0.clamp(bx + inset, bx + bw - inset);
        let y = if dy > 0.0 { by + bh - 1.0 } else { by + 1.0 };
        p.move_to(x - base, y);
        p.line_to(tip.0, tip.1);
        p.line_to(x + base, y);
    } else {
        let y = tip.1.clamp(by + inset, by + bh - inset);
        let x = if dx > 0.0 { bx + bw - 1.0 } else { bx + 1.0 };
        p.move_to(x, y - base);
        p.line_to(tip.0, tip.1);
        p.line_to(x, y + base);
    }
    p.close();
    p.finish()
}
