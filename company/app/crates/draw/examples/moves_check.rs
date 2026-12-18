//! Strips of 24 frames of each move for the four built-in characters, to look at: the poses `layers_at`
//! gives (`editor_core::pose::pose_at`) drawn by this crate. One picture per move, a row per character.
//!   cargo run -p editor-draw --example moves_check -- <folder>

use editor_core::pose::{TimedMove, pose_at};
use editor_core::{Expression, Figure, MoveKind};
use editor_draw::{Pixmap, draw_figure};
use tiny_skia::{Color, PixmapPaint, Transform};

const CELL: u32 = 96;
const FRAMES: i64 = 24;

fn main() {
    let dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "moves-check".into());
    std::fs::create_dir_all(&dir).unwrap();
    let steady = |kind, strength| TimedMove {
        kind,
        from: -1000,
        until: 1000,
        strength,
        speed: 1.0,
        angle: 0.0,
    };
    // (file name, face, moves, walk across the cell)
    let cases: Vec<(&str, Expression, Vec<TimedMove>, bool)> = vec![
        (
            "waddle-across",
            Expression::Happy,
            vec![steady(MoveKind::Waddle, 1.0)],
            true,
        ),
        (
            "shake-and-sweat",
            Expression::Scared,
            vec![steady(MoveKind::Shake, 1.0), steady(MoveKind::Sweat, 1.0)],
            false,
        ),
        (
            "bounce",
            Expression::Laugh,
            vec![steady(MoveKind::Bounce, 1.0)],
            false,
        ),
        (
            "spin",
            Expression::Shocked,
            vec![TimedMove {
                kind: MoveKind::Spin,
                from: 0,
                until: FRAMES,
                strength: 1.0,
                speed: 1.0,
        angle: 0.0,
            }],
            false,
        ),
        (
            "bob",
            Expression::Calm,
            vec![steady(MoveKind::Bob, 1.0)],
            false,
        ),
        (
            "tears",
            Expression::Sad,
            vec![steady(MoveKind::Tears, 1.0)],
            false,
        ),
        (
            "steam",
            Expression::Angry,
            vec![steady(MoveKind::Steam, 1.0)],
            false,
        ),
    ];
    for (name, face, moves, across) in cases {
        let rows = editor_core::figure::BUILT_IN.len() as u32;
        let mut out = Pixmap::new(CELL * FRAMES as u32, CELL * rows).unwrap();
        out.fill(Color::from_rgba8(0x1d, 0x1b, 0x2e, 0xff));
        for (row, like) in editor_core::figure::BUILT_IN.iter().enumerate() {
            let figure = Figure::built_in(like, None).unwrap();
            for frame in 0..FRAMES {
                let moved = pose_at(face, false, Some(&figure), &moves, frame, 30.0, 7);
                let picture =
                    draw_figure(&figure, &moved.pose, CELL * 2 / 3, CELL * 2 / 3).unwrap();
                let walk = if across {
                    (frame as f32 / (FRAMES - 1) as f32 - 0.5) * CELL as f32 * 0.4
                } else {
                    0.0
                };
                let half = (CELL * 2 / 3) as f32 / 2.0;
                let x = frame as f32 * CELL as f32
                    + (CELL as f32 / 2.0 - half)
                    + walk
                    + moved.shift.0 * half;
                let y =
                    row as f32 * CELL as f32 + (CELL as f32 / 2.0 - half) + moved.shift.1 * half;
                out.draw_pixmap(
                    x as i32,
                    y as i32,
                    picture.as_ref(),
                    &PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
            }
        }
        out.save_png(format!("{dir}/{name}.png")).unwrap();
        println!("{dir}/{name}.png");
    }
}
