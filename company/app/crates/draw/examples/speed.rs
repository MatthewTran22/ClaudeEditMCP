//! How long a character takes to draw. Run with --release:
//!   cargo run --release -p editor-draw --example speed
use editor_core::Figure;
use editor_draw::{draw_figure, draw_figure_into, samples};
use std::time::Instant;

fn main() {
    for like in editor_core::figure::BUILT_IN {
        let figure = Figure::built_in(like, None).unwrap();
        for size in [64_u32, 256, 512] {
            let mut pix = editor_draw::Pixmap::new(size, size).unwrap();
            let n = 400;
            let start = Instant::now();
            for i in 0..n {
                pix.fill(tiny_skia::Color::TRANSPARENT);
                draw_figure_into(&mut pix, &figure, &samples::stressed(i, 1.0));
            }
            let each = start.elapsed().as_secs_f64() * 1000.0 / n as f64;
            println!(
                "{like:6} {size:3} px: {each:.3} ms a frame (shaking, sweating, clearing included)"
            );
        }
    }
    let _ = draw_figure;
}
