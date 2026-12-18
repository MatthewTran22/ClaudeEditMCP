//! The table of test poses: each built-in character, each face, sweat, tears, steam, a waddle in
//! mid-step, a squash, and a bubble with its tail. The native tests write them to pictures and keep
//! their fingerprints; the same table is drawn as wasm and compared (see `tools/compare.mjs`).

use editor_core::{BubbleKind, Droplet, Expression, Figure, MoveKind, PartPose, Pose, PropKind};
use tiny_skia::Pixmap;

use crate::{draw_bubble, draw_figure, draw_prop};

pub enum What {
    Figure(Figure, Pose),
    Prop(PropKind, Pose),
    /// Kind, body box (parts of the picture: left, top, width, height) and tail tip.
    Bubble(BubbleKind, [f32; 4], (f32, f32)),
}

pub struct Sample {
    pub name: String,
    pub what: What,
}

fn figure(like: &str) -> Figure {
    Figure::built_in(like, None).expect("a built-in character")
}

fn drop(kind: MoveKind, x: f32, y: f32, size: f32, opacity: f32) -> Droplet {
    Droplet {
        kind,
        x,
        y,
        size,
        opacity,
    }
}

pub fn pose_with(expression: Expression, f: impl FnOnce(&mut Pose)) -> Pose {
    let mut p = Pose::resting(expression, false);
    f(&mut p);
    p
}

/// The 12 poses of the plan.
pub fn all() -> Vec<Sample> {
    let s = |name: &str, what| Sample {
        name: name.into(),
        what,
    };
    vec![
        s(
            "blob-calm",
            What::Figure(figure("blob"), Pose::resting(Expression::Calm, false)),
        ),
        s(
            "bot-happy",
            What::Figure(figure("bot"), Pose::resting(Expression::Happy, false)),
        ),
        s(
            "bean-laugh",
            What::Figure(figure("bean"), Pose::resting(Expression::Laugh, false)),
        ),
        s(
            "block-scared",
            What::Figure(figure("block"), Pose::resting(Expression::Scared, false)),
        ),
        s(
            "blob-angry-steam",
            What::Figure(
                figure("blob"),
                pose_with(Expression::Angry, |p| {
                    p.drops = vec![
                        drop(MoveKind::Steam, -0.5, -0.75, 0.35, 0.9),
                        drop(MoveKind::Steam, 0.55, -0.85, 0.3, 0.6),
                    ];
                }),
            ),
        ),
        s(
            "bot-sad-tears",
            What::Figure(
                figure("bot"),
                pose_with(Expression::Sad, |p| {
                    p.drops = vec![
                        drop(MoveKind::Tears, -0.4, -0.3, 0.32, 1.0),
                        drop(MoveKind::Tears, 0.42, -0.1, 0.26, 0.6),
                    ];
                }),
            ),
        ),
        s(
            "bean-shocked",
            What::Figure(figure("bean"), Pose::resting(Expression::Shocked, false)),
        ),
        s(
            "block-dead",
            What::Figure(figure("block"), Pose::resting(Expression::Dead, false)),
        ),
        s(
            "blob-stressed",
            What::Figure(figure("blob"), stressed(3, 1.0)),
        ),
        s(
            "block-waddle",
            What::Figure(
                figure("block"),
                pose_with(Expression::Happy, |p| {
                    p.turn = 7.0;
                    p.body.dy = -0.04;
                    p.leg_left = PartPose {
                        turn: 28.0,
                        dx: 0.0,
                        dy: 0.0,
                    };
                    p.leg_right = PartPose {
                        turn: -28.0,
                        dx: 0.0,
                        dy: 0.0,
                    };
                    p.arm_left = PartPose {
                        turn: -20.0,
                        dx: 0.0,
                        dy: 0.0,
                    };
                    p.arm_right = PartPose {
                        turn: 20.0,
                        dx: 0.0,
                        dy: 0.0,
                    };
                }),
            ),
        ),
        s(
            "bean-bounce-squash",
            What::Figure(
                figure("bean"),
                pose_with(Expression::Happy, |p| {
                    p.stretch_x = 1.25;
                    p.stretch_y = 0.78;
                }),
            ),
        ),
        s(
            "bubble-talk",
            What::Bubble(BubbleKind::Talk, [0.06, 0.06, 0.88, 0.5], (0.3, 0.95)),
        ),
    ]
}

/// A shaking, sweating character: `frame` 0, 1, 2... gives a different jitter and falling drops, from
/// the frame number alone. The real moves are core's (K2); this is for tests and the still frames.
pub fn stressed(frame: u32, strength: f32) -> Pose {
    // A fixed little table instead of maths: the jitter snaps from side to side.
    const JITTER: [(f32, f32, f32); 6] = [
        (0.05, -0.02, 3.0),
        (-0.04, 0.03, -2.5),
        (0.06, 0.01, 2.0),
        (-0.05, -0.03, -3.5),
        (0.03, 0.02, 3.5),
        (-0.06, 0.0, -2.0),
    ];
    let (dx, dy, turn) = JITTER[(frame % 6) as usize];
    let mut pose = Pose::resting(Expression::Scared, false);
    pose.body.dx = dx * strength;
    pose.body.dy = dy * strength;
    pose.turn = turn * strength;
    pose.head.dx = -dx * 0.5 * strength;
    // Drops start at the head and fall and fade over 12 frames, a new one every 4.
    for n in 0..3_u32 {
        let age = (frame + n * 4) % 12;
        let t = age as f32 / 12.0;
        let side = if n % 2 == 0 { -1.0 } else { 1.0 };
        pose.drops.push(drop(
            MoveKind::Sweat,
            side * (0.75 + 0.1 * n as f32),
            -0.4 + t * 1.1,
            0.3,
            1.0 - t * t,
        ));
    }
    pose
}

/// All ten props, resting.
pub fn props() -> Vec<(String, PropKind)> {
    use PropKind::*;
    [
        ("sweat", Sweat),
        ("tear", Tear),
        ("exclaim", Exclaim),
        ("question", Question),
        ("anger", Anger),
        ("heart", Heart),
        ("star", Star),
        ("skull", Skull),
        ("fire", Fire),
        ("zzz", Zzz),
    ]
    .into_iter()
    .map(|(n, k)| (n.to_string(), k))
    .collect()
}

/// Draw a sample in a square of `size` pixels.
pub fn render(sample: &Sample, size: u32) -> Option<Pixmap> {
    match &sample.what {
        What::Figure(f, pose) => draw_figure(f, pose, size, size),
        What::Prop(k, pose) => draw_prop(*k, pose, size, size),
        What::Bubble(kind, body, tip) => {
            let s = size as f32;
            draw_bubble(
                *kind,
                size,
                size,
                [body[0] * s, body[1] * s, body[2] * s, body[3] * s],
                (tip.0 * s, tip.1 * s),
                (s * 0.012).max(1.5),
            )
        }
    }
}

/// Names of the cases the wasm check draws: every built-in character in every face, the 12 poses, and
/// the ten props, in a fixed order. `render_case(i, size)` draws case `i`.
pub fn case_names() -> Vec<String> {
    let mut names = Vec::new();
    for like in editor_core::figure::BUILT_IN {
        for e in crate::EXPRESSIONS {
            names.push(format!("{like}-{e:?}").to_lowercase());
        }
    }
    names.extend(all().into_iter().map(|s| format!("pose-{}", s.name)));
    names.extend(props().into_iter().map(|(n, _)| format!("prop-{n}")));
    names
}

pub fn render_case(index: usize, size: u32) -> Option<Pixmap> {
    let faces = editor_core::figure::BUILT_IN.len() * crate::EXPRESSIONS.len();
    if index < faces {
        let like = editor_core::figure::BUILT_IN[index / crate::EXPRESSIONS.len()];
        let e = crate::EXPRESSIONS[index % crate::EXPRESSIONS.len()];
        return draw_figure(&figure(like), &Pose::resting(e, false), size, size);
    }
    let index = index - faces;
    let poses = all();
    if index < poses.len() {
        return render(&poses[index], size);
    }
    let (_, kind) = props().into_iter().nth(index - poses.len())?;
    draw_prop(kind, &Pose::default(), size, size)
}
