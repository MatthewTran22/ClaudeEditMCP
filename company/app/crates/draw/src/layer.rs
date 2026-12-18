//! One call for everything the player draws with this crate: a `Layer`'s paint at a size in pixels.
//! The export and the page both call it, so the choice of drawer, the line width of a bubble and the
//! way a face goes over a picture are the same on both sides.

use editor_core::layers::Paint;
use editor_core::{Figure, FigureId};
use tiny_skia::Pixmap;

use crate::{draw_bubble, draw_figure, draw_figure_into, draw_prop};

/// The line round a speech bubble, in pixels, for a picture this high.
pub fn bubble_line(height: u32) -> f32 {
    (height as f32 * 0.025).max(2.0)
}

/// The picture of a character, prop, bubble or decor (a face and drops over the person's own picture),
/// `width` by `height` pixels, premultiplied. `under` is drawn first (a character whose body is a picture
/// of the person's own: the same size as the result). None for paint this crate does not draw.
pub fn draw_layer(
    paint: &Paint,
    figures: &[Figure],
    width: u32,
    height: u32,
    under: Option<&Pixmap>,
) -> Option<Pixmap> {
    let (w, h) = (width as f32, height as f32);
    match paint {
        Paint::Figure { figure, pose } => {
            let figure = figures.iter().find(|f| f.id == *figure)?;
            match under {
                Some(picture) if picture.width() == width && picture.height() == height => {
                    let mut pix = picture.clone();
                    draw_figure_into(&mut pix, figure, pose);
                    Some(pix)
                }
                _ => draw_figure(figure, pose, width, height),
            }
        }
        Paint::Prop { kind, pose } => draw_prop(*kind, pose, width, height),
        Paint::Bubble { kind, body, tip } => draw_bubble(
            *kind,
            width,
            height,
            [body[0] * w, body[1] * h, body[2] * w, body[3] * h],
            (tip.0 * w, tip.1 * h),
            bubble_line(height),
        ),
        Paint::Decor { face, pose } => {
            let figure = Figure {
                id: FigureId(0),
                name: String::new(),
                parts: Vec::new(),
                face: face.clone(),
                picture: None,
                outline: None,
            };
            draw_figure(&figure, pose, width, height)
        }
        _ => None,
    }
}

/// The pixels as a canvas's `putImageData` wants them: red, green, blue, then see-through not
/// multiplied in. (`Pixmap::data` keeps the colours multiplied by it.)
pub fn straight_rgba(pix: &Pixmap) -> Vec<u8> {
    let mut out = pix.data().to_vec();
    for p in out.as_chunks_mut::<4>().0 {
        let a = u32::from(p[3]);
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    out
}
