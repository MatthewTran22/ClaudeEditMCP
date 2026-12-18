//! Writes pictures to look at: every character in every face, the 12 test poses, the ten props, and a
//! strip of a stressed character shaking and sweating.
//!   cargo run -p editor-draw --example sheets -- <folder>

use editor_core::{Figure, Pose};
use editor_draw::samples;
use editor_draw::{EXPRESSIONS, Pixmap, draw_figure, draw_prop};
use tiny_skia::{Color, PixmapPaint, Transform};

/// Cells of `cell` pixels on a light backdrop, `columns` to a row.
fn sheet(pictures: &[Pixmap], cell: u32, columns: u32, back: Color) -> Pixmap {
    let rows = (pictures.len() as u32).div_ceil(columns);
    let mut out = Pixmap::new(cell * columns, cell * rows).unwrap();
    out.fill(back);
    for (i, p) in pictures.iter().enumerate() {
        let (x, y) = ((i as u32 % columns) * cell, (i as u32 / columns) * cell);
        out.draw_pixmap(
            x as i32,
            y as i32,
            p.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    out
}

fn main() {
    let dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "draw-check".into());
    std::fs::create_dir_all(&dir).unwrap();
    let back = Color::from_rgba8(0xe9, 0xe4, 0xd6, 0xff);
    let panel = Color::from_rgba8(0x1d, 0x1b, 0x2e, 0xff);

    let mut faces = Vec::new();
    for like in editor_core::figure::BUILT_IN {
        let figure = Figure::built_in(like, None).unwrap();
        for e in EXPRESSIONS {
            faces.push(draw_figure(&figure, &Pose::resting(e, false), 160, 160).unwrap());
        }
    }
    sheet(&faces, 160, 8, back)
        .save_png(format!("{dir}/faces.png"))
        .unwrap();

    let poses: Vec<Pixmap> = samples::all()
        .iter()
        .map(|s| samples::render(s, 200).unwrap())
        .collect();
    sheet(&poses, 200, 4, back)
        .save_png(format!("{dir}/poses.png"))
        .unwrap();

    let props: Vec<Pixmap> = samples::props()
        .iter()
        .map(|(_, k)| draw_prop(*k, &Pose::default(), 160, 160).unwrap())
        .collect();
    sheet(&props, 160, 5, panel)
        .save_png(format!("{dir}/props.png"))
        .unwrap();

    // The stressed one: 12 frames, shaking and sweating, one picture each and a strip of all of them.
    let figure = Figure::built_in("blob", None).unwrap();
    let frames: Vec<Pixmap> = (0..12)
        .map(|n| draw_figure(&figure, &samples::stressed(n, 1.0), 220, 220).unwrap())
        .collect();
    for (n, f) in frames.iter().enumerate() {
        let mut one = Pixmap::new(220, 220).unwrap();
        one.fill(panel);
        one.draw_pixmap(
            0,
            0,
            f.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        one.save_png(format!("{dir}/stressed-{n:02}.png")).unwrap();
    }
    sheet(&frames, 220, 6, panel)
        .save_png(format!("{dir}/stressed-strip.png"))
        .unwrap();
    println!("pictures are in {dir}");
}
