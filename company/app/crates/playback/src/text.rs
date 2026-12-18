//! Draws words to a picture.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use editor_core::{Refused, refused};
use editor_messages::TextPicture;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

/// Red, green, blue and see-through for each pixel, row by row. Colours are not multiplied by the last one.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// The words, just large enough to hold them with their outline and background. Lines are centred.
///
/// Sizes are parts of the frame's height, so the preview and the export, which ask with different frame
/// sizes, show the same thing.
pub fn draw(what: &TextPicture) -> Result<Picture, Refused> {
    if what.frame_width == 0 || what.frame_height == 0 {
        return Err(refused(
            "cannot_draw",
            "The frame has no size, so words cannot be drawn for it.",
        ));
    }
    // The same words are asked for again and again while a caption stays up, so remember the last few.
    let key = format!("{what:?}");
    if let Some(done) = memory().lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return Ok(done.as_ref().clone());
    }
    let picture = draw_new(what)?;
    let mut remembered = memory().lock().unwrap_or_else(|e| e.into_inner());
    if remembered.len() >= 48 {
        remembered.clear();
    }
    remembered.insert(key, Arc::new(picture.clone()));
    Ok(picture)
}

fn memory() -> &'static Mutex<HashMap<String, Arc<Picture>>> {
    static MEMORY: OnceLock<Mutex<HashMap<String, Arc<Picture>>>> = OnceLock::new();
    MEMORY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The fonts of this computer, looked at once.
fn fonts() -> &'static fontdb::Database {
    static FONTS: OnceLock<fontdb::Database> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db
    })
}

fn draw_new(what: &TextPicture) -> Result<Picture, Refused> {
    let db = fonts();
    let weight = if what.look.bold {
        fontdb::Weight::BOLD
    } else {
        fontdb::Weight::NORMAL
    };
    // The font asked for, then the ones every Windows has, then whatever sans serif there is.
    let wanted = [
        fontdb::Family::Name(&what.look.font),
        fontdb::Family::Name("Segoe UI"),
        fontdb::Family::Name("Arial"),
        fontdb::Family::SansSerif,
    ];
    let query = fontdb::Query {
        families: &wanted,
        weight,
        ..fontdb::Query::default()
    };
    let no_font = || {
        refused(
            "no_font",
            format!(
                "The font {} is not on this computer, and neither is a stand-in.",
                what.look.font
            ),
        )
    };
    let id = db.query(&query).ok_or_else(no_font)?;
    db.with_face_data(id, |data, index| render(data, index, what))
        .ok_or_else(no_font)?
}

/// One word, placed in its line.
struct Placed {
    /// Counted from the first word of the text.
    number: usize,
    text: String,
    width: f32,
}

fn render(data: &[u8], index: u32, what: &TextPicture) -> Result<Picture, Refused> {
    let broken = |e: &str| refused("cannot_draw", format!("Can't draw the words: {e}"));
    let face = ttf_parser::Face::parse(data, index).map_err(|e| broken(&e.to_string()))?;
    let look = &what.look;
    let em = (look.size * what.frame_height as f32).max(6.0);
    let scale = em / f32::from(face.units_per_em());
    let (ascent, descent) = (
        f32::from(face.ascender()) * scale,
        -f32::from(face.descender()) * scale,
    );
    let line_height = (ascent + descent) * 1.08;

    let advance = |c: char| {
        face.glyph_index(c)
            .and_then(|g| face.glyph_hor_advance(g))
            .map_or(em * 0.3, |a| f32::from(a) * scale)
    };
    let space = advance(' ');
    let measure = |word: &str| word.chars().map(advance).sum::<f32>();

    let colour = |text: &str| {
        parse_colour(text).ok_or_else(|| {
            refused(
                "bad_colour",
                format!("{text} is not a colour. Write it as #rrggbb."),
            )
        })
    };
    let fill = colour(&look.colour)?;
    let outline = look.outline.as_deref().map(colour).transpose()?;
    let background = look.background.as_deref().map(colour).transpose()?;
    let highlight = what
        .highlight
        .as_ref()
        .map(|h| colour(&h.colour).map(|c| (h.word, c)))
        .transpose()?;

    let outline_width = if outline.is_some() { em * 0.14 } else { 0.0 };
    let (pad_x, pad_y) = if background.is_some() {
        (em * 0.35, em * 0.18)
    } else {
        (0.0, 0.0)
    };
    let margin = outline_width / 2.0 + 2.0;
    let room = if what.one_line {
        f32::MAX
    } else {
        (what.widest * what.frame_width as f32 - 2.0 * (pad_x + margin)).max(em)
    };
    let lead = what
        .lead
        .as_ref()
        .map(|(word, c)| colour(c).map(|c| (word.clone(), c)))
        .transpose()?;

    // Break into lines. A new line in the text stays one, and a word too long for a line stands alone.
    let mut lines: Vec<Vec<Placed>> = Vec::new();
    let mut number = 0;
    for (at, paragraph) in what.text.split('\n').enumerate() {
        let mut line: Vec<Placed> = Vec::new();
        let mut used = 0.0;
        // The lead word stands first, in its own colour. It is not counted among the words of the text.
        if at == 0
            && let Some((word, _)) = &lead
        {
            let width = measure(word);
            used += width;
            line.push(Placed {
                number: usize::MAX,
                text: word.clone(),
                width,
            });
        }
        for word in paragraph.split_whitespace() {
            let width = measure(word);
            if !line.is_empty() && used + space + width > room {
                lines.push(std::mem::take(&mut line));
                used = 0.0;
            }
            used += if line.is_empty() {
                width
            } else {
                space + width
            };
            line.push(Placed {
                number,
                text: word.to_string(),
                width,
            });
            number += 1;
        }
        lines.push(line);
    }
    let line_width = |line: &Vec<Placed>| {
        line.iter().map(|w| w.width).sum::<f32>() + space * line.len().saturating_sub(1) as f32
    };
    let widest = lines.iter().map(line_width).fold(0.0, f32::max);

    let (width, height) = (
        (widest + 2.0 * (pad_x + margin)).ceil(),
        (line_height * lines.len() as f32 + 2.0 * (pad_y + margin)).ceil(),
    );
    if width < 1.0 || width > 8192.0 || height > 8192.0 {
        return Err(broken("the picture would be too big"));
    }
    let mut pixmap = Pixmap::new(width as u32, height as u32)
        .ok_or_else(|| broken("no room for the picture"))?;

    if let Some(c) = background {
        let corner = if what.round > 0.0 {
            what.round * line_height
        } else {
            em * 0.25
        };
        if let Some(path) = rounded_box(0.0, 0.0, width, height, corner) {
            pixmap.fill_path(
                &path,
                &paint(c),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    // Draw every outline before any fill, so that one word's outline never eats into its neighbour.
    let mut words: Vec<(Path, [u8; 4], bool)> = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        let baseline = pad_y
            + margin
            + row as f32 * line_height
            + (line_height - ascent - descent) / 2.0
            + ascent;
        let mut x = pad_x + margin + (widest - line_width(line)) / 2.0;
        for word in line {
            let mut shape = Shape {
                path: PathBuilder::new(),
                x,
                y: baseline,
                scale,
            };
            let mut at = x;
            for c in word.text.chars() {
                if let Some(glyph) = face.glyph_index(c) {
                    shape.x = at;
                    face.outline_glyph(glyph, &mut shape);
                }
                at += advance(c);
            }
            let colour = match (&highlight, &lead) {
                (_, Some((_, lead_colour))) if word.number == usize::MAX => *lead_colour,
                (Some((number, colour)), _) if *number == word.number => *colour,
                _ => fill,
            };
            if let Some(path) = shape.path.finish() {
                words.push((path, colour, word.number == usize::MAX));
            }
            x += word.width + space;
        }
    }
    if let Some(c) = outline {
        let stroke = Stroke {
            width: outline_width,
            line_join: LineJoin::Round,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        for (path, _, _) in &words {
            pixmap.stroke_path(path, &paint(c), &stroke, Transform::identity(), None);
        }
    }
    for (path, c, bold) in &words {
        pixmap.fill_path(
            path,
            &paint(*c),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        // The lead word (a chat name) is bold: a thin line of its own colour round each letter thickens it.
        if *bold {
            let thick = Stroke {
                width: em * 0.06,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(path, &paint(*c), &thick, Transform::identity(), None);
        }
    }

    // The drawing keeps colours multiplied by see-through; the picture we hand out does not.
    let mut pixels = pixmap.take();
    for p in pixels.as_chunks_mut::<4>().0 {
        let a = u32::from(p[3]);
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Ok(Picture {
        width: width as u32,
        height: height as u32,
        pixels,
    })
}

fn paint(c: [u8; 4]) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(c[0], c[1], c[2], c[3]));
    paint.anti_alias = true;
    paint
}

/// "#rrggbb", "#rgb" or "#rrggbbaa".
fn parse_colour(text: &str) -> Option<[u8; 4]> {
    let hex = text.strip_prefix('#')?;
    let digit = |i: usize| u8::from_str_radix(hex.get(i..i + 1)?, 16).ok();
    let pair = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    match hex.len() {
        3 => Some([digit(0)? * 17, digit(1)? * 17, digit(2)? * 17, 255]),
        6 => Some([pair(0)?, pair(2)?, pair(4)?, 255]),
        8 => Some([pair(0)?, pair(2)?, pair(4)?, pair(6)?]),
        _ => None,
    }
}

fn rounded_box(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let mut b = PathBuilder::new();
    b.move_to(x + r, y);
    b.line_to(x + w - r, y);
    b.quad_to(x + w, y, x + w, y + r);
    b.line_to(x + w, y + h - r);
    b.quad_to(x + w, y + h, x + w - r, y + h);
    b.line_to(x + r, y + h);
    b.quad_to(x, y + h, x, y + h - r);
    b.line_to(x, y + r);
    b.quad_to(x, y, x + r, y);
    b.close();
    b.finish()
}

/// Collects a glyph's outline as a path in pixels. Font units go up, pixels go down.
struct Shape {
    path: PathBuilder,
    /// Where the glyph's origin is, in pixels.
    x: f32,
    y: f32,
    scale: f32,
}

impl Shape {
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.scale, self.y - y * self.scale)
    }
}

impl ttf_parser::OutlineBuilder for Shape {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.path.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.path.line_to(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let ((x1, y1), (x, y)) = (self.at(x1, y1), self.at(x, y));
        self.path.quad_to(x1, y1, x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let ((x1, y1), (x2, y2), (x, y)) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.path.cubic_to(x1, y1, x2, y2, x, y);
    }
    fn close(&mut self) {
        self.path.close();
    }
}

/// The same picture as a PNG file, for the page.
pub fn to_png(picture: &Picture) -> Result<Vec<u8>, Refused> {
    let failed =
        |e: png::EncodingError| refused("cannot_draw", format!("Can't write the picture: {e}"));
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

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::TextLook;
    use editor_core::layers::Highlight;

    fn ask(text: &str, look: TextLook, widest: f32) -> TextPicture {
        TextPicture {
            text: text.into(),
            look,
            highlight: None,
            widest,
            frame_width: 1280,
            frame_height: 720,
            lead: None,
            one_line: false,
            round: 0.0,
        }
    }

    fn plain() -> TextLook {
        TextLook {
            outline: None,
            background: None,
            ..TextLook::default()
        }
    }

    /// The box around the pixels that have any colour in them: left, top, right, bottom.
    fn ink(p: &Picture) -> (u32, u32, u32, u32) {
        let (mut l, mut t, mut r, mut b) = (p.width, p.height, 0, 0);
        for y in 0..p.height {
            for x in 0..p.width {
                if p.pixels[((y * p.width + x) * 4 + 3) as usize] > 40 {
                    (l, t, r, b) = (l.min(x), t.min(y), r.max(x), b.max(y));
                }
            }
        }
        (l, t, r, b)
    }

    fn count(p: &Picture, test: impl Fn(&[u8]) -> bool) -> usize {
        p.pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| test(&px[..]))
            .count()
    }

    #[test]
    fn it_draws_words_and_the_size_follows_the_frame() {
        let small = draw(&ask("Hello world", plain(), 0.9)).unwrap();
        assert!(
            small.width > 100 && small.height > 30,
            "{}x{}",
            small.width,
            small.height
        );
        assert!(
            count(&small, |p| p[3] > 200 && p[0] > 240) > 200,
            "white ink"
        );
        let mut big = ask("Hello world", plain(), 0.9);
        big.frame_width = 2560;
        big.frame_height = 1440;
        let big = draw(&big).unwrap();
        let ratio = big.width as f32 / small.width as f32;
        assert!(
            (ratio - 2.0).abs() < 0.1,
            "twice the frame, twice the words: {ratio}"
        );
    }

    #[test]
    fn long_words_wrap_at_the_widest_and_lines_are_centred() {
        let text = "one two three four five six seven eight nine ten";
        let wide = draw(&ask(text, plain(), 0.95)).unwrap();
        let narrow = draw(&ask(text, plain(), 0.3)).unwrap();
        assert!(
            narrow.height > wide.height * 2,
            "{} against {}",
            narrow.height,
            wide.height
        );
        assert!(
            narrow.width as f32 <= 0.3 * 1280.0 + 2.0,
            "narrow was {}",
            narrow.width
        );
        // A short word under a long one sits in the middle.
        let two = draw(&ask("a very long first line\nhi", plain(), 0.95)).unwrap();
        let rows = two.height / 2;
        let mut part = two.clone();
        part.pixels = two.pixels[(rows * two.width * 4) as usize..].to_vec();
        part.height = two.height - rows;
        let (l, _, r, _) = ink(&part);
        let middle = (l + r) as f32 / 2.0;
        assert!(
            (middle - two.width as f32 / 2.0).abs() < 6.0,
            "second line's middle {middle} of {}",
            two.width
        );
    }

    #[test]
    fn outline_background_bold_and_highlight() {
        let base = draw(&ask("Wow", plain(), 0.9)).unwrap();
        let outlined = draw(&ask(
            "Wow",
            TextLook {
                outline: Some("#000000".into()),
                ..plain()
            },
            0.9,
        ))
        .unwrap();
        assert!(
            count(&outlined, |p| p[3] > 200 && p[0] < 20) > 100,
            "black outline"
        );
        assert!(outlined.width > base.width);

        let boxed = draw(&ask(
            "Wow",
            TextLook {
                background: Some("#ff0000".into()),
                ..plain()
            },
            0.9,
        ))
        .unwrap();
        assert!(
            count(&boxed, |p| p[3] == 255 && p[0] == 255 && p[1] == 0)
                > (boxed.width * boxed.height / 3) as usize,
            "red box behind"
        );
        // The corners of a rounded box are empty.
        assert_eq!(boxed.pixels[3], 0);

        let normal = draw(&ask(
            "Wow wow",
            TextLook {
                bold: false,
                ..plain()
            },
            0.9,
        ))
        .unwrap();
        let bold = draw(&ask(
            "Wow wow",
            TextLook {
                bold: true,
                ..plain()
            },
            0.9,
        ))
        .unwrap();
        assert!(bold.width > normal.width, "bold is wider");

        let mut lit = ask("one two three", plain(), 0.9);
        lit.highlight = Some(Highlight {
            word: 1,
            colour: "#ffe14d".into(),
        });
        let lit = draw(&lit).unwrap();
        assert!(
            count(&lit, |p| p[3] > 200 && p[0] > 240 && p[2] < 120) > 100,
            "yellow word"
        );
        assert!(
            count(&lit, |p| p[3] > 200 && p[2] > 240) > 100,
            "the others stay white"
        );
    }

    #[test]
    fn bad_colours_and_empty_frames_are_refused_not_drawn() {
        let mut look = plain();
        look.colour = "white".into();
        assert_eq!(draw(&ask("x", look, 0.9)).unwrap_err().code, "bad_colour");
        let mut empty = ask("x", plain(), 0.9);
        empty.frame_height = 0;
        assert_eq!(draw(&empty).unwrap_err().code, "cannot_draw");
    }

    #[test]
    fn the_picture_becomes_a_png() {
        let picture = draw(&ask("Hello", TextLook::default(), 0.9)).unwrap();
        let png = to_png(&picture).unwrap();
        assert_eq!(&png[1..4], b"PNG");
    }
}
