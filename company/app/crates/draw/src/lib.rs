//! The one drawer for the little characters and props. The export draws with it natively and the page
//! draws with it as wasm, into a canvas, so both look the same. Pure Rust on `tiny-skia`: no files, no
//! threads, no fonts, no clock, no random numbers. The same input gives the same pixels.
//!
//! - `draw_figure(&Figure, &Pose, width, height) -> Option<Pixmap>`: a character in a pose, on clear.
//! - `draw_figure_into(&mut Pixmap, &Figure, &Pose)`: the same onto pixels already there (a picture).
//! - `draw_prop(PropKind, &Pose, width, height) -> Option<Pixmap>`: one of the ten props.
//! - `draw_bubble(kind, width, height, body, tip, edge) -> Option<Pixmap>`: the shape behind bubble words.
//! - `samples::all()`: the 12 test poses (and `figure::EXPRESSIONS`), for tests and for the page's check.
//!
//! The picture is `width` by `height` pixels of premultiplied RGBA (`Pixmap::data()`), which is what a
//! canvas's `putImageData` wants after un-premultiplying (`Pixmap::demultiply` does it).
//! A character is fitted into the middle of the box from its own bounds, the same for every pose.
//! Whole-body turn and squash are round the middle of those bounds; a part turns round its middle (a
//! line, such as an arm or leg, round its first end: the shoulder or hip). Droplets are in the character's
//! own units and are not turned or flipped with the body: `layers_at` has already put them where they go.

mod bubble;
mod colour;
mod droplets;
mod face;
pub mod figure;
mod layer;
mod props;
pub mod samples;
mod shapes;

pub use bubble::draw_bubble;
pub use layer::{bubble_line, draw_layer, straight_rgba};
pub use figure::{EXPRESSIONS, bounds, draw_figure, draw_figure_into, fit};
pub use props::{draw_prop, draw_prop_into};
pub use tiny_skia::{Color, Pixmap};

/// A short number for a picture: the same pixels always give the same number. For golden tests.
pub fn fingerprint(pix: &Pixmap) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in pix.data() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}
