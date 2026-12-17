//! Draws words to a picture.

use editor_core::{Refused, refused};
use editor_messages::TextPicture;

/// Red, green, blue and see-through for each pixel, row by row. Colours are not multiplied by the last one.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// The words, just large enough to hold them with their outline and background. Lines are centred.
///
/// For the playback engineer.
pub fn draw(_what: &TextPicture) -> Result<Picture, Refused> {
    Err(refused("not_built", "Drawing words is not built yet."))
}

/// The same picture as a PNG file, for the page.
pub fn to_png(picture: &Picture) -> Result<Vec<u8>, Refused> {
    let failed = |e: png::EncodingError| refused("cannot_draw", format!("Can't write the picture: {e}"));
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, picture.width, picture.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(&picture.pixels).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(bytes)
}
