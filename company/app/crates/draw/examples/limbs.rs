//! Every character at 64 and 256 px on a dark, a light and a busy background, to see that it reads on
//! all of them. `limbs <folder> <name>` writes `<name>.png`; `limbs <folder> --join a b out` puts two
//! pictures side by side.
use editor_core::{Expression, Figure, PartPose, Pose};
use editor_draw::{Pixmap, draw_figure};
use tiny_skia::{Color, PixmapPaint, Transform};

fn busy(w: u32, h: u32) -> Pixmap {
    let mut p = Pixmap::new(w, h).unwrap();
    let mut seed: u32 = 12345;
    let data = p.data_mut();
    for y in 0..h {
        for x in 0..w {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let n = (seed >> 24) as u8;
            // Blocks of noise in game-like colours, so that edges and flat colour both occur.
            let block = ((x / 12 + y / 12) % 3) as u8;
            let i = ((y * w + x) * 4) as usize;
            let base = [[40, 90, 60], [110, 80, 40], [60, 60, 120]][block as usize];
            for c in 0..3 {
                data[i + c] = (base[c] as u16 + (n / 4) as u16).min(255) as u8;
            }
            data[i + 3] = 255;
        }
    }
    p
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = args[0].clone();
    std::fs::create_dir_all(&dir).unwrap();
    if args[1] == "--join" {
        let a = Pixmap::load_png(&args[2]).unwrap();
        let b = Pixmap::load_png(&args[3]).unwrap();
        let mut out = Pixmap::new(a.width() + b.width() + 20, a.height().max(b.height())).unwrap();
        out.fill(Color::from_rgba8(0x80, 0x80, 0x80, 0xff));
        out.draw_pixmap(
            0,
            0,
            a.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        out.draw_pixmap(
            a.width() as i32 + 20,
            0,
            b.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        out.save_png(&args[4]).unwrap();
        return;
    }
    // 4 characters, each with a 256 px and a 64 px cell, on 3 backgrounds.
    let (cw, ch) = (330, 256);
    let mut sheet = Pixmap::new(cw * 4, ch * 3).unwrap();
    let backs: [Option<Color>; 3] = [
        Some(Color::from_rgba8(0x11, 0x11, 0x11, 0xff)),
        Some(Color::from_rgba8(0xf5, 0xf0, 0xe6, 0xff)),
        None,
    ];
    let mut pose = Pose::resting(Expression::Happy, false);
    pose.leg_left = PartPose {
        turn: 25.0,
        dx: 0.0,
        dy: 0.0,
    };
    pose.leg_right = PartPose {
        turn: -25.0,
        dx: 0.0,
        dy: 0.0,
    };
    pose.arm_left = PartPose {
        turn: -30.0,
        dx: 0.0,
        dy: 0.0,
    };
    pose.arm_right = PartPose {
        turn: 30.0,
        dx: 0.0,
        dy: 0.0,
    };
    for (row, back) in backs.iter().enumerate() {
        for (col, like) in editor_core::figure::BUILT_IN.iter().enumerate() {
            let (x, y) = (col as u32 * cw, row as u32 * ch);
            let mut cell = match back {
                Some(c) => {
                    let mut p = Pixmap::new(cw, ch).unwrap();
                    p.fill(*c);
                    p
                }
                None => busy(cw, ch),
            };
            let figure = Figure::built_in(like, None).unwrap();
            for (size, at) in [(256_u32, 0_i32), (64, 262)] {
                let pic = draw_figure(&figure, &pose, size, size).unwrap();
                cell.draw_pixmap(
                    at,
                    if size == 64 { 96 } else { 0 },
                    pic.as_ref(),
                    &PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
            }
            sheet.draw_pixmap(
                x as i32,
                y as i32,
                cell.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }
    sheet.save_png(format!("{dir}/{}.png", args[1])).unwrap();
}
