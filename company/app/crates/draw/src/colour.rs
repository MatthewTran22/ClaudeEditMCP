//! "#rgb", "#rgba", "#rrggbb" and "#rrggbbaa" to a colour. Anything else is a plain grey, so a bad
//! colour never stops a frame.

use tiny_skia::Color;

pub fn grey() -> Color {
    Color::from_rgba8(0x80, 0x80, 0x80, 0xff)
}

pub fn parse(text: &str) -> Color {
    let hex = text.trim().trim_start_matches('#');
    let digit = |i: usize| u8::from_str_radix(hex.get(i..i + 1)?, 16).ok();
    let pair = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    let rgba = match hex.len() {
        3 | 4 => (|| {
            let a = if hex.len() == 4 { digit(3)? * 17 } else { 255 };
            Some((digit(0)? * 17, digit(1)? * 17, digit(2)? * 17, a))
        })(),
        6 | 8 => (|| {
            let a = if hex.len() == 8 { pair(6)? } else { 255 };
            Some((pair(0)?, pair(2)?, pair(4)?, a))
        })(),
        _ => None,
    };
    rgba.map_or(grey(), |(r, g, b, a)| Color::from_rgba8(r, g, b, a))
}
