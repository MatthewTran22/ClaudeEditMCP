//! The ten props: emoji-like drawings of our own, flat colours with a thick dark edge. Each is drawn in
//! units of -1 to 1, y down.

use editor_core::{Pose, PropKind};
use tiny_skia::{Color, Path, PathBuilder, Pixmap, Transform};

use crate::droplets::draw_droplets;
use crate::shapes::{fill, line, oval, poly, rrect, stroke, teardrop};

fn edge() -> Color {
    Color::from_rgba8(0x1a, 0x1a, 0x1a, 0xff)
}
const EDGE_WIDTH: f32 = 0.09;

fn solid(pix: &mut Pixmap, path: Option<Path>, colour: Color, ts: Transform) {
    if let Some(p) = path {
        fill(pix, &p, colour, ts);
        stroke(pix, &p, edge(), EDGE_WIDTH, ts);
    }
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba8(r, g, b, 0xff)
}

/// A thick stroke with a dark edge: draw it wide in the edge colour, then narrower in its own.
fn bold(pix: &mut Pixmap, path: Option<Path>, colour: Color, width: f32, ts: Transform) {
    if let Some(p) = path {
        stroke(pix, &p, edge(), width + EDGE_WIDTH * 2.0, ts);
        stroke(pix, &p, colour, width, ts);
    }
}

/// The prop in the middle of a box of `width` by `height` pixels. The pose can turn, squash or flip it.
pub fn draw_prop(kind: PropKind, pose: &Pose, width: u32, height: u32) -> Option<Pixmap> {
    let mut pix = Pixmap::new(width, height)?;
    draw_prop_into(&mut pix, kind, pose);
    Some(pix)
}

pub fn draw_prop_into(pix: &mut Pixmap, kind: PropKind, pose: &Pose) {
    let (w, h) = (pix.width() as f32, pix.height() as f32);
    let half = w.min(h) * 0.4;
    let flip = if pose.flip { -1.0 } else { 1.0 };
    let world =
        Transform::from_translate(w / 2.0, h / 2.0).pre_concat(Transform::from_scale(half, half));
    let ts = world
        .pre_concat(Transform::from_rotate(pose.turn))
        .pre_concat(Transform::from_scale(
            flip * pose.stretch_x.max(0.05),
            pose.stretch_y.max(0.05),
        ));
    let pix = &mut *pix;
    match kind {
        PropKind::Sweat => {
            solid(pix, teardrop(0.0, 0.3, 0.52), rgb(0x7a, 0xcf, 0xff), ts);
            fill_shine(pix, ts);
        }
        PropKind::Tear => {
            solid(pix, teardrop(0.0, 0.25, 0.45), rgb(0x4f, 0xa8, 0xf0), ts);
            fill_shine(pix, ts);
        }
        PropKind::Exclaim => {
            solid(
                pix,
                rrect(0.0, -0.3, 0.46, 1.1, 0.12),
                rgb(0xff, 0x3b, 0x3b),
                ts,
            );
            solid(
                pix,
                rrect(0.0, 0.78, 0.46, 0.46, 0.12),
                rgb(0xff, 0x3b, 0x3b),
                ts,
            );
        }
        PropKind::Question => {
            let mut p = PathBuilder::new();
            p.move_to(-0.45, -0.5);
            p.cubic_to(-0.45, -1.05, 0.55, -1.05, 0.55, -0.45);
            p.cubic_to(0.55, -0.05, 0.0, -0.05, 0.0, 0.3);
            bold(pix, p.finish(), rgb(0xff, 0xc8, 0x2e), 0.3, ts);
            solid(
                pix,
                rrect(0.0, 0.82, 0.34, 0.34, 0.08),
                rgb(0xff, 0xc8, 0x2e),
                ts,
            );
        }
        PropKind::Anger => {
            // The cross vein: four crescents round an empty middle.
            for (sx, sy) in [(1.0_f32, 1.0_f32), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                let mut p = PathBuilder::new();
                p.move_to(0.12 * sx, 0.95 * sy);
                p.quad_to(0.3 * sx, 0.3 * sy, 0.95 * sx, 0.12 * sy);
                p.quad_to(0.7 * sx, 0.7 * sy, 0.12 * sx, 0.95 * sy);
                p.close();
                solid(pix, p.finish(), rgb(0xe8, 0x2c, 0x2c), ts);
            }
        }
        PropKind::Heart => {
            let mut p = PathBuilder::new();
            p.move_to(0.0, 0.85);
            p.cubic_to(-1.0, 0.2, -0.9, -0.65, -0.42, -0.65);
            p.cubic_to(-0.12, -0.65, 0.0, -0.45, 0.0, -0.32);
            p.cubic_to(0.0, -0.45, 0.12, -0.65, 0.42, -0.65);
            p.cubic_to(0.9, -0.65, 1.0, 0.2, 0.0, 0.85);
            p.close();
            solid(pix, p.finish(), rgb(0xff, 0x4d, 0x7d), ts);
            if let Some(p) = oval(-0.45, -0.3, 0.22, 0.14) {
                fill(pix, &p, Color::WHITE, ts);
            }
        }
        PropKind::Star => {
            let pts = [
                (0.0, -0.95),
                (0.2351, -0.3236),
                (0.9035, -0.2936),
                (0.3804, 0.1236),
                (0.5584, 0.7686),
                (0.0, 0.4),
                (-0.5584, 0.7686),
                (-0.3804, 0.1236),
                (-0.9035, -0.2936),
                (-0.2351, -0.3236),
            ];
            solid(pix, poly(&pts, true), rgb(0xff, 0xd2, 0x1f), ts);
        }
        PropKind::Skull => {
            solid(pix, oval(0.0, -0.2, 1.6, 1.4), Color::WHITE, ts);
            solid(pix, rrect(0.0, 0.55, 0.95, 0.55, 0.1), Color::WHITE, ts);
            // The cranium again without its edge, so the two parts join.
            if let Some(p) = oval(0.0, -0.2, 1.52, 1.32) {
                fill(pix, &p, Color::WHITE, ts);
            }
            for x in [-0.36_f32, 0.36] {
                if let Some(p) = oval(x, -0.2, 0.46, 0.5) {
                    fill(pix, &p, edge(), ts);
                }
            }
            if let Some(p) = poly(&[(0.0, 0.08), (-0.09, 0.28), (0.09, 0.28)], true) {
                fill(pix, &p, edge(), ts);
            }
            for x in [-0.24_f32, 0.0, 0.24] {
                if let Some(p) = line(x, 0.4, x, 0.78) {
                    stroke(pix, &p, edge(), 0.06, ts);
                }
            }
        }
        PropKind::Fire => {
            let mut p = PathBuilder::new();
            p.move_to(0.05, -1.0);
            p.cubic_to(0.25, -0.5, 0.9, -0.3, 0.72, 0.38);
            p.cubic_to(0.62, 0.86, 0.22, 1.0, 0.0, 1.0);
            p.cubic_to(-0.22, 1.0, -0.62, 0.86, -0.72, 0.38);
            p.cubic_to(-0.85, -0.2, -0.35, -0.3, 0.05, -1.0);
            p.close();
            solid(pix, p.finish(), rgb(0xff, 0x7a, 0x1a), ts);
            let mut q = PathBuilder::new();
            q.move_to(0.0, 0.0);
            q.cubic_to(0.14, 0.25, 0.4, 0.4, 0.3, 0.68);
            q.cubic_to(0.24, 0.88, 0.08, 0.92, 0.0, 0.92);
            q.cubic_to(-0.08, 0.92, -0.26, 0.88, -0.3, 0.68);
            q.cubic_to(-0.38, 0.4, -0.12, 0.3, 0.0, 0.0);
            q.close();
            if let Some(q) = q.finish() {
                fill(pix, &q, rgb(0xff, 0xdd, 0x44), ts);
            }
        }
        PropKind::Zzz => {
            for (cx, cy, s) in [
                (-0.6_f32, 0.62_f32, 0.2_f32),
                (-0.05, 0.08, 0.28),
                (0.5, -0.5, 0.38),
            ] {
                let z = poly(
                    &[
                        (cx - s, cy - s),
                        (cx + s, cy - s),
                        (cx - s, cy + s),
                        (cx + s, cy + s),
                    ],
                    false,
                );
                bold(pix, z, rgb(0xb8, 0xd8, 0xff), 0.16, ts);
            }
        }
    }
    draw_droplets(pix, &pose.drops, world);
}

fn fill_shine(pix: &mut Pixmap, ts: Transform) {
    if let Some(p) = oval(-0.2, 0.35, 0.18, 0.3) {
        fill(pix, &p, Color::WHITE, ts);
    }
}
