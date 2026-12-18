//! Sweat, tears and steam: little things that leave the character, drawn in the character's units
//! (the same as its parts) with their own fade.

use editor_core::{Droplet, MoveKind};
use tiny_skia::{Color, Pixmap, Transform};

use crate::shapes::{at, fill, oval, teardrop};

fn sweat() -> Color {
    Color::from_rgba8(0x7a, 0xcf, 0xff, 0xff)
}
fn tear() -> Color {
    Color::from_rgba8(0x4f, 0xa8, 0xf0, 0xff)
}
fn steam() -> Color {
    Color::from_rgba8(0xf2, 0xf2, 0xf2, 0xff)
}
fn edge() -> Color {
    Color::from_rgba8(0x1a, 0x1a, 0x1a, 0xff)
}

fn faded(c: Color, opacity: f32) -> Color {
    Color::from_rgba(
        c.red(),
        c.green(),
        c.blue(),
        c.alpha() * opacity.clamp(0.0, 1.0),
    )
    .unwrap_or(c)
}

pub fn draw_droplets(pix: &mut Pixmap, drops: &[Droplet], base: Transform) {
    for drop in drops.iter().take(editor_core::Pose::MOST_DROPS) {
        if drop.opacity <= 0.0 || drop.size <= 0.0 {
            continue;
        }
        let ts = base.pre_concat(at(drop.x, drop.y));
        let r = drop.size;
        match drop.kind {
            MoveKind::Steam => {
                // A puff: three round lumps.
                for (dx, dy, k) in [(-0.5, 0.2, 0.7), (0.0, -0.1, 1.0), (0.5, 0.2, 0.7)] {
                    if let Some(p) = oval(dx * r, dy * r, 1.1 * r * k, 1.1 * r * k) {
                        fill(pix, &p, faded(steam(), drop.opacity), ts);
                    }
                }
            }
            kind => {
                let body = if kind == MoveKind::Tears {
                    tear()
                } else {
                    sweat()
                };
                // The edge is a slightly larger drop underneath: a fill is much cheaper than a stroke.
                if let Some(p) = teardrop(0.0, 0.0, r * 0.5 * 1.25) {
                    fill(pix, &p, faded(edge(), drop.opacity), ts);
                }
                if let Some(p) = teardrop(0.0, 0.0, r * 0.5) {
                    fill(pix, &p, faded(body, drop.opacity), ts);
                }
                // A shine on the round side.
                if let Some(p) = oval(-r * 0.15, r * 0.1, r * 0.14, r * 0.2) {
                    fill(pix, &p, faded(Color::WHITE, drop.opacity * 0.9), ts);
                }
            }
        }
    }
}
