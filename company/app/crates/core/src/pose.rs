//! From moves to a `Pose`, for one frame. Pure arithmetic on the frame number, the item's id and the
//! settings: no clock, no random numbers (a "random" jitter is a hash of the item id and the tick), so a
//! frame is the same however often and in whatever order it is asked for.
//!
//! Units are the character's own square (-1 to 1 across, y down), as in `crates/draw`. Whole-body
//! turn and squash go into the `Pose`; moving the whole body is `Moved::shift`, which `layers_at`
//! turns into a move of the layer's box (so a hop is not cut by the character's own box).
//! Droplets are in the same units and stay inside -1 to 1, because the drawer does not turn them with
//! the body.
//!
//! Every move has a period; at `speed` 1 and `strength` 1:
//! shake 0.5 s (12 jumps of 1/24 s, which snap), bob 0.8 s, waddle 0.6 s (one full step of both legs),
//! bounce 0.9 s (a hop and a squash on landing), sweat 1.0 s, tears 0.9 s, steam 1.2 s, spin: whole
//! turns, as many as fit (at least one), ending exactly upright. A move eases in over 6 frames at
//! its start and out over 6 at its end, so the first and last frame of a move are at rest.

use std::f32::consts::TAU;

use crate::creative::*;

/// Frames over which a move reaches full strength, and goes away again.
pub const RAMP: i64 = 6;
/// How long a flinch lasts when it is not given an end.
pub const FLINCH_FRAMES: i64 = 12;

/// A move with its time worked out: frames after the item starts, `until` not included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimedMove {
    pub kind: MoveKind,
    pub from: i64,
    pub until: i64,
    pub strength: f32,
    pub speed: f32,
    /// For a flinch: degrees, 0 right, 90 down.
    pub angle: f32,
}

/// A pose and how far the whole body has moved (own units, y down).
#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub pose: Pose,
    pub shift: (f32, f32),
}

fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A number from -1 to 1 that depends only on its three inputs.
pub fn unit(seed: u32, a: i64, b: u32) -> f32 {
    let h = mix(u64::from(seed) ^ mix(a as u64 ^ (u64::from(b) << 40)));
    ((h >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
}

/// Where in its cycle a move is, 0 to 1, for a cycle of `period` seconds. Worked out in `f64`, so a
/// move that lasts for hours is as exact at its end as at its start.
fn phase(t: f64, period: f64) -> f32 {
    (t / period).rem_euclid(1.0) as f32
}

fn smooth(p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    p * p * (3.0 - 2.0 * p)
}

/// Where the head is, and where the face: `[left, top, right, bottom]` of the head (or the body when
/// there is no head part, or the unit square when there is nothing), and `(x, y, size)` of the face.
pub fn head_box(figure: Option<&Figure>) -> [f32; 4] {
    let Some(figure) = figure else {
        return [-0.5, -0.7, 0.5, 0.0];
    };
    let extent = |tag: PartTag| {
        let mut b: Option<[f32; 4]> = None;
        for part in figure.parts.iter().filter(|p| p.tag == tag) {
            let (l, t, r, bt) = match &part.shape {
                FigureShape::Rect { x, y, w, h, .. } | FigureShape::Ellipse { x, y, w, h } => (
                    x - w.abs() / 2.0,
                    y - h.abs() / 2.0,
                    x + w.abs() / 2.0,
                    y + h.abs() / 2.0,
                ),
                FigureShape::Poly(points) => {
                    let xs = points.iter().map(|p| p.0);
                    let ys = points.iter().map(|p| p.1);
                    (
                        xs.clone().fold(f32::MAX, f32::min),
                        ys.clone().fold(f32::MAX, f32::min),
                        xs.fold(f32::MIN, f32::max),
                        ys.fold(f32::MIN, f32::max),
                    )
                }
                FigureShape::Line { x1, y1, x2, y2 } => {
                    (x1.min(*x2), y1.min(*y2), x1.max(*x2), y1.max(*y2))
                }
            };
            b = Some(match b {
                None => [l, t, r, bt],
                Some(o) => [o[0].min(l), o[1].min(t), o[2].max(r), o[3].max(bt)],
            });
        }
        b
    };
    extent(PartTag::Head)
        .or_else(|| extent(PartTag::Body))
        .unwrap_or([-0.5, -0.7, 0.5, 0.0])
}

fn face_spot(figure: Option<&Figure>) -> (f32, f32, f32) {
    match figure.and_then(|f| f.face.as_ref()) {
        Some(face) => (face.x, face.y, face.size),
        None => {
            let [l, t, r, b] = head_box(figure);
            ((l + r) / 2.0, (t + b) / 2.0, (r - l) * 0.6)
        }
    }
}

fn drop(kind: MoveKind, x: f32, y: f32, size: f32, opacity: f32) -> Droplet {
    Droplet {
        kind,
        x: x.clamp(-0.95, 0.95),
        y: y.clamp(-0.95, 0.95),
        size,
        opacity: opacity.clamp(0.0, 1.0),
    }
}

/// The pose at `since` frames after the thing began. `figure` places the drops (head and face); with
/// none, a head in the upper middle is assumed (a picture of the person's own).
pub fn pose_at(
    expression: Expression,
    flip: bool,
    figure: Option<&Figure>,
    moves: &[TimedMove],
    since: i64,
    fps: f32,
    seed: u32,
) -> Moved {
    let mut pose = Pose::resting(expression, flip);
    let mut shift = (0.0f32, 0.0f32);
    let [hl, ht, hr, hb] = head_box(figure);
    let (hx, hw, hh) = ((hl + hr) / 2.0, (hr - hl) / 2.0, hb - ht);
    let (fx, fy, fs) = face_spot(figure);
    for (index, m) in moves.iter().enumerate() {
        if since < m.from || since >= m.until || m.strength <= 0.0 {
            continue;
        }
        let seed = seed.wrapping_add(index as u32 * 7919);
        let ramp = ((since - m.from) as f32 / RAMP as f32)
            .min((m.until - since - 1) as f32 / RAMP as f32)
            .clamp(0.0, 1.0);
        let s = m.strength * ramp;
        let speed = m.speed.max(0.01);
        let t = (since - m.from) as f64 / f64::from(fps) * f64::from(speed);
        match m.kind {
            MoveKind::Shake => {
                let tick = (t * 24.0).floor() as i64;
                let k = tick.rem_euclid(12);
                shift.0 += 0.05 * s * unit(seed, k, 1);
                shift.1 += 0.05 * s * unit(seed, k, 2);
                pose.turn += 2.5 * s * unit(seed, k, 3);
            }
            MoveKind::Bob => {
                let wave = (phase(t, 0.8) * TAU).sin();
                pose.head.dy += 0.08 * s * wave;
                shift.1 += 0.03 * s * wave;
            }
            MoveKind::Waddle => {
                let wave = (phase(t, 0.6) * TAU).sin();
                pose.turn += 6.0 * s * wave;
                pose.leg_left.turn += 26.0 * s * wave;
                pose.leg_right.turn -= 26.0 * s * wave;
                pose.arm_left.turn -= 16.0 * s * wave;
                pose.arm_right.turn += 16.0 * s * wave;
                shift.1 -= 0.05 * s * wave.abs();
            }
            MoveKind::Bounce => {
                let phase = phase(t, 0.9);
                if phase < 0.8 {
                    let p = phase / 0.8;
                    let air = 4.0 * p * (1.0 - p);
                    shift.1 -= 0.5 * s * air;
                    pose.stretch_y *= 1.0 + 0.08 * s * air;
                    pose.stretch_x *= 1.0 - 0.04 * s * air;
                } else {
                    let squash = ((phase - 0.8) / 0.2 * std::f32::consts::PI).sin();
                    pose.stretch_y *= 1.0 - 0.22 * s * squash;
                    pose.stretch_x *= 1.0 + 0.16 * s * squash;
                }
            }
            MoveKind::Flinch => {
                // Knocked away quickly (the first fifth), then back to rest by the last frame. Not
                // eased by the ramp: its own shape is at rest at both ends.
                let length = (m.until - m.from - 1).max(1) as f32;
                let p = ((since - m.from) as f32 / length).clamp(0.0, 1.0);
                let away = if p < 0.2 {
                    smooth(p / 0.2)
                } else {
                    1.0 - smooth((p - 0.2) / 0.8)
                };
                let (sin, cos) = m.angle.to_radians().sin_cos();
                let reach = 0.3 * m.strength * away;
                shift.0 += reach * cos;
                shift.1 += reach * sin;
                pose.turn += 7.0 * m.strength * away * cos;
            }
            MoveKind::Brace => {
                let length = (m.until - m.from - 1).max(1) as f32;
                let p = ((since - m.from) as f32 / length).clamp(0.0, 1.0);
                // `strain`: how squeezed it is (0 to 1, then a little stretched as it springs);
                // `knock`: the recoil when the push gives.
                let (strain, knock) = if p < 0.7 {
                    ((p / 0.7).powi(3), 0.0)
                } else {
                    let u = (p - 0.7) / 0.3;
                    let sine = (u * std::f32::consts::PI).sin();
                    (1.0 - smooth((u * 1.6).min(1.0)) - 0.3 * sine, sine)
                };
                let (sin, cos) = m.angle.to_radians().sin_cos();
                let squeeze = 0.1 * m.strength * strain;
                // Squeezed toward the far edge of the push: the body's size shrinks along the push and
                // its middle moves so that the far edge stays where it was.
                pose.stretch_x *= 1.0 - squeeze * cos.abs();
                pose.stretch_y *= 1.0 - squeeze * sin.abs();
                shift.0 += squeeze * cos.abs() * cos.signum();
                shift.1 += squeeze * sin.abs() * sin.signum();
                let away = 0.22 * m.strength * knock + 0.04 * m.strength * strain.max(0.0);
                shift.0 += away * cos;
                shift.1 += away * sin;
                pose.turn += 4.0 * m.strength * knock * cos;
            }
            MoveKind::Spin => {
                // Whole turns, eased, ending upright on the last frame. Strength is not used.
                let length = (m.until - m.from - 1).max(1);
                let seconds = length as f32 / fps;
                let turns = (m.strength * speed * seconds / 1.2).round().max(1.0);
                let along = ((since - m.from) as f32 / length as f32).clamp(0.0, 1.0);
                pose.turn += 360.0 * turns * smooth(along);
            }
            MoveKind::Sweat => {
                let n = (1.0 + 1.5 * m.strength).round().clamp(1.0, 4.0) as i64;
                for i in 0..n {
                    let phase = phase(t + i as f64 / n as f64, 1.0);
                    let side = if i % 2 == 0 { -1.0 } else { 1.0 };
                    let x0 = hx + side * hw * (0.5 + 0.2 * unit(seed, i, 4).abs());
                    let y0 = ht + 0.3 * hh;
                    let opacity = smooth(phase / 0.12) * (1.0 - smooth((phase - 0.65) / 0.35));
                    pose.drops.push(drop(
                        MoveKind::Sweat,
                        x0 + side * 0.25 * phase,
                        y0 + 0.8 * phase * phase,
                        0.3,
                        opacity * ramp,
                    ));
                }
            }
            MoveKind::Tears => {
                let streams = if m.strength > 1.5 { 2 } else { 1 };
                for (e, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                    for k in 0..streams {
                        let phase = phase(t + (k as f64 * 0.5 + 0.13 * e as f64) * 0.9, 0.9);
                        let opacity = smooth(phase / 0.1) * (1.0 - smooth((phase - 0.7) / 0.3));
                        pose.drops.push(drop(
                            MoveKind::Tears,
                            fx + side * 0.25 * fs + side * 0.05 * phase,
                            fy + 0.15 * fs + 0.75 * phase.powf(1.5),
                            0.22,
                            opacity * ramp,
                        ));
                    }
                }
            }
            MoveKind::Steam => {
                let n = (1.0 + m.strength).round().clamp(1.0, 3.0) as i64;
                for i in 0..n {
                    let phase = phase(t + i as f64 / n as f64 * 1.2, 1.2);
                    let spread = (i as f32 - (n - 1) as f32 / 2.0) * hw * 0.6;
                    let wobble = 0.08 * ((phase + i as f32 / n as f32) * TAU).sin();
                    let y0 = ht.max(-0.55);
                    let opacity = smooth(phase / 0.1) * (1.0 - phase);
                    pose.drops.push(drop(
                        MoveKind::Steam,
                        hx + spread + wobble,
                        y0 - 0.4 * phase,
                        0.2 + 0.25 * phase,
                        opacity * 0.9 * ramp,
                    ));
                }
            }
        }
    }
    pose.drops.truncate(Pose::MOST_DROPS);
    Moved { pose, shift }
}
