//! Chat pop-ups as layers: one text layer per visible line. Everything comes from the frame, the
//! item's id and the lines, with no clock and no random numbers, so a frame is the same however
//! often it is asked for. Lines are the ones written into the chat and, when it has a `log`, those
//! of the recording's own chat (`Library::chat`), which follow the footage through cuts.

use crate::creative::*;
use crate::layers::{Layer, LayerKey, Paint, eased, fade, layer};
use crate::layout::{Layout, PlacedItem};
use crate::library::Library;
use crate::project::*;
use crate::time::{Frames, Ticks};

/// A column holds this many lines.
pub const MOST_SHOWN: usize = 7;
/// A line is cut with "..." after this many characters.
pub const LONGEST_LINE: usize = 40;
const RISE: &str = "#000000b3";

/// Twelve colours for names that bring none, picked by a hash of the name.
pub const PALETTE: [&str; 12] = [
    "#ff4d4d", "#ff9f1a", "#ffd23f", "#9be15d", "#2ecc71", "#1abc9c", "#3fc1ff", "#4d7cff",
    "#9b6dff", "#d96cff", "#ff6cb0", "#c9a27a",
];

const FIRST: [&str; 20] = [
    "pixel", "turbo", "salty", "cosmic", "soggy", "mega", "tiny", "spicy", "lucky", "sleepy",
    "crispy", "neon", "rusty", "fuzzy", "wobbly", "silent", "grumpy", "jolly", "frosty", "dizzy",
];
const SECOND: [&str; 10] = [
    "goblin", "waffle", "otter", "toaster", "pigeon", "wizard", "noodle", "badger", "potato",
    "gecko",
];

/// 200 invented handles: 20 words times 10 words. Never a real person's.
pub fn auto_name(n: usize) -> String {
    format!("{}{}", FIRST[n % 20], SECOND[(n / 20) % 10])
}

fn hash(a: u64, b: u64) -> u64 {
    // FNV-1a over the eight bytes of each.
    let mut h: u64 = 0xcbf29ce484222325;
    for byte in a.to_le_bytes().into_iter().chain(b.to_le_bytes()) {
        h ^= u64::from(byte);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn hash_text(text: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for byte in text.bytes() {
        h ^= u64::from(byte);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// The same name always has the same colour.
pub fn colour_of(name: &str) -> &'static str {
    PALETTE[(hash_text(&name.to_lowercase()) % 12) as usize]
}

/// One line that is on its way or on screen.
struct Seen {
    key: u16,
    name: String,
    colour: String,
    text: String,
    /// Frames since it came in.
    age: i64,
}

pub fn cut_line(text: &str) -> String {
    let text = text.trim().replace('\n', " ");
    if text.chars().count() <= LONGEST_LINE {
        text
    } else {
        let head: String = text.chars().take(LONGEST_LINE - 3).collect();
        format!("{}...", head.trim_end())
    }
}

pub fn layers(
    library: Option<&Library>,
    t: &Timeline,
    layout: &Layout,
    item: &Item,
    placed: &PlacedItem,
    frame: Frames,
) -> Vec<Layer> {
    let What::Chat {
        lines,
        log,
        style,
        place,
        size,
        every,
    } = &item.what
    else {
        return Vec::new();
    };
    let fps = 1.0 / Frames(1).seconds(t.rate).max(1e-9);
    let since = (frame - placed.from).0;

    let mut seen: Vec<Seen> = Vec::new();
    // The lines written here, each after the one before.
    let mut at = 0i64;
    let base = item.id.0 as usize;
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            at += line.after.unwrap_or(*every).0.max(0);
        }
        let age = since - at;
        if age < 0 {
            break;
        }
        let name = if line.name.trim().eq_ignore_ascii_case("auto") {
            auto_name(base.wrapping_mul(7).wrapping_add(i.wrapping_mul(37)))
        } else {
            line.name.trim().to_string()
        };
        let colour = line
            .colour
            .clone()
            .unwrap_or_else(|| colour_of(&name).to_string());
        seen.push(Seen {
            key: i as u16,
            name,
            colour,
            text: cut_line(&line.text),
            age,
        });
    }
    // The recording's own chat, as it was said in the footage under the playhead.
    if let (Some(from), Some(library)) = (log, library)
        && let Some(chat) = library.chat.get(&from.media)
        && let Some(on) = layout.clip_at(frame)
    {
        let clip = &t.main[on.index];
        if matches!(clip.source, Source::Media(m) if m == from.media) {
            let now = clip.footage_at(frame - on.from, t.rate);
            let last = now.min(Ticks(from.to.0 - 1));
            let upto = chat.upto(last);
            let first = chat.between(from.from, from.to).start;
            for index in (first.max(upto.saturating_sub(MOST_SHOWN + 2))..upto).rev() {
                let m = &chat.messages[index];
                let age = t.rate.frames(now - m.at, clip.speed_percent).0;
                let colour = m
                    .colour
                    .clone()
                    .unwrap_or_else(|| colour_of(&m.name).to_string());
                seen.push(Seen {
                    key: 1000u16.wrapping_add((index % 60000) as u16),
                    name: m.name.clone(),
                    colour,
                    text: cut_line(&m.text),
                    age,
                });
            }
        }
    }
    // Newest first.
    seen.sort_by_key(|s| (s.age, std::cmp::Reverse(s.key)));

    let line_height = size * 1.35;
    let (life, rise) = match style {
        ChatStyle::Rise => (4.0, 6),
        ChatStyle::Burst => (2.0, 3),
        ChatStyle::Pop => (1.5, 6),
    };
    let life_frames = (life * fps) as i64;
    let out_frames = ((0.3 * fps) as i64).max(1);
    let look = TextLook {
        bold: false,
        size: *size,
        colour: "#ffffff".into(),
        outline: None,
        background: Some(RISE.into()),
        ..TextLook::default()
    };
    let mut out = Vec::new();
    // How far the lines newer than this one have not yet pushed it up: each newer line, while it
    // comes in, leaves its place free for less than a whole line.
    let mut held = 0.0f32;
    for (rank, s) in seen.iter().enumerate() {
        if s.age > life_frames {
            // Older than its life: gone, and it takes no slot.
            continue;
        }
        let into = fade(Frames(s.age), Frames(rise));
        let gone = fade(Frames(life_frames - s.age), Frames(out_frames));
        let (x, y, opacity, scale);
        match style {
            ChatStyle::Rise | ChatStyle::Burst => {
                let spot = rank as f32 - held;
                held += 1.0 - eased(into, Ease::Soft);
                if rank >= MOST_SHOWN || spot >= MOST_SHOWN as f32 {
                    continue;
                }
                let bottom = place.y + (MOST_SHOWN as f32 / 2.0 - 0.5) * line_height;
                // Its own arrival lifts it a little from below.
                let below = (1.0 - eased(into, Ease::Soft)) * line_height;
                x = place.x;
                y = bottom - spot * line_height + below;
                opacity = (MOST_SHOWN as f32 - spot).clamp(0.0, 1.0) * gone * into.max(0.2);
                scale = 1.0;
            }
            ChatStyle::Pop => {
                let h = hash(item.id.0 as u64, u64::from(s.key));
                let (h1, h2) = (
                    (h & 0xffff) as f32 / 65535.0,
                    ((h >> 16) & 0xffff) as f32 / 65535.0,
                );
                x = place.x + (h1 - 0.5) * place.width * 0.5;
                y = place.y + (h2 - 0.5) * (MOST_SHOWN as f32 - 1.0) * line_height;
                let away = fade(Frames(life_frames - s.age), Frames(6));
                opacity = into.min(away);
                scale = 0.6 + 0.4 * eased(into.min(away), Ease::Overshoot);
            }
        }
        out.push(Layer {
            x,
            y,
            width: place.width,
            height: 0.0,
            scale,
            opacity,
            ..layer(
                LayerKey::Line(item.id, s.key),
                Paint::Text {
                    text: s.text.clone(),
                    look: look.clone(),
                    highlight: None,
                    lead: Some((format!("{}:", s.name), s.colour.clone())),
                    one_line: true,
                    round: 0.3,
                },
            )
        });
    }
    // Back to front: the oldest first, so the newest is drawn last.
    out.reverse();
    out
}
