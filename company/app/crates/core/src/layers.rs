//! What is on screen at one frame, as a plain list from back to front. The page, the graphics card and
//! the processor all draw from this list, so the preview and the export cannot disagree. All easing,
//! fades and shakes are worked out here; whoever draws only places rectangles.

use serde::{Deserialize, Serialize};

use crate::captions::Caption;
use crate::layout::{Layout, PlacedItem};
use crate::project::*;
use crate::time::{Frames, Rate, Ticks};

/// One picture to draw. Sizes and places are parts of the frame: 0.5, 0.5 is its middle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    /// The same from frame to frame, so the page can keep one element for it.
    pub key: LayerKey,
    pub paint: Paint,
    pub x: f32,
    pub y: f32,
    /// For text: the widest it may be before it wraps.
    pub width: f32,
    /// Zero for text: its height follows from the words.
    pub height: f32,
    /// Extra growth around its middle, such as a pop. Already counted in for everything but text.
    pub scale: f32,
    /// Degrees.
    pub turn: f32,
    pub opacity: f32,
    pub crop: Crop,
    /// How far to blur, as a part of the frame's height.
    pub blur: f32,
    pub grey: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LayerKey {
    Clip(ClipId),
    /// The blurred copy behind a clip that does not fill the frame.
    Behind(ClipId),
    Item(ItemId),
    Caption,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Paint {
    /// `at` is the moment in the file. Speed tells a player how fast to run between frames.
    Video {
        media: MediaId,
        at: Ticks,
        speed_percent: u32,
    },
    /// One held moment of a video.
    Frozen {
        media: MediaId,
        at: Ticks,
    },
    Image {
        media: MediaId,
    },
    /// A gif, `at` this moment of its loop.
    Loop {
        media: MediaId,
        at: Ticks,
    },
    Text {
        text: String,
        look: TextLook,
        highlight: Option<Highlight>,
    },
    Colour {
        colour: String,
    },
    /// Blurs what is already drawn inside its box.
    BlurBox,
}

/// The word being said, counted from the first in the text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Highlight {
    pub word: usize,
    pub colour: String,
}

const HIGHLIGHT: &str = "#ffe14d";
const BACKGROUND_BLUR: f32 = 0.04;

pub fn layers_at(
    project: &Project,
    t: &Timeline,
    layout: &Layout,
    captions: &[Caption],
    frame: Frames,
) -> Vec<Layer> {
    let mut layers = Vec::new();
    let showing = |lane: LaneKind| !t.lane(lane).hidden;
    let on = |p: &&PlacedItem| p.from <= frame && frame < p.to && showing(t.items[p.index].lane);
    let mut items: Vec<&PlacedItem> = layout.items.iter().filter(on).collect();
    items.sort_by_key(|p| (p.row, p.from));

    if showing(LaneKind::Main) {
        main_picture(project, t, layout, frame, &mut layers);
    }
    // Effects change the main picture only, never the words or pictures on top of it.
    for placed in items
        .iter()
        .filter(|p| t.items[p.index].lane == LaneKind::Effects)
    {
        effect(&t.items[placed.index], placed, frame, t.rate, &mut layers);
    }
    for lane in [LaneKind::Overlay, LaneKind::Text] {
        for placed in items.iter().filter(|p| t.items[p.index].lane == lane) {
            layers.extend(thing_on_top(
                project,
                t,
                &t.items[placed.index],
                placed,
                frame,
            ));
        }
    }
    if showing(LaneKind::Captions) {
        layers.extend(caption_layer(t, captions, frame));
    }
    layers
}

fn layer(key: LayerKey, paint: Paint) -> Layer {
    Layer {
        key,
        paint,
        x: 0.5,
        y: 0.5,
        width: 1.0,
        height: 1.0,
        scale: 1.0,
        turn: 0.0,
        opacity: 1.0,
        crop: Crop::default(),
        blur: 0.0,
        grey: false,
    }
}

// ---- The main video ----

fn main_picture(
    project: &Project,
    t: &Timeline,
    layout: &Layout,
    frame: Frames,
    layers: &mut Vec<Layer>,
) {
    let Some(placed) = layout.clip_at(frame) else {
        return;
    };
    let clip = &t.main[placed.index];
    let at = clip.footage_at(frame - placed.from, t.rate);
    let Some(media) = clip.media().and_then(|id| project.media(id)) else {
        return;
    };
    let Some((width, height)) = media.kind.size() else {
        return;
    };
    let paint = match (&clip.source, &media.kind) {
        (Source::Freeze { at, .. }, _) => Paint::Frozen {
            media: media.id,
            at: *at,
        },
        (_, MediaKind::Image { .. }) => Paint::Image { media: media.id },
        (_, MediaKind::Loop { length, .. }) => Paint::Loop {
            media: media.id,
            at: Ticks(at.0.rem_euclid(length.0.max(1))),
        },
        _ => Paint::Video {
            media: media.id,
            at,
            speed_percent: clip.speed_percent,
        },
    };
    let opacity =
        fade(frame - placed.from, clip.fade_in).min(fade_out(placed.to - frame, clip.fade_out));
    // How wide the picture is compared to the frame, when both are equally high.
    let ratio = width as f32 / height.max(1) as f32 / t.shape.ratio();
    let same_shape = (ratio - 1.0).abs() < 0.01;
    let fill = if ratio > 1.0 {
        (ratio, 1.0)
    } else {
        (1.0, 1.0 / ratio)
    };
    let whole = clip.fit.unwrap_or(t.fit) == Fit::Whole && !same_shape;
    if whole {
        layers.push(Layer {
            width: fill.0,
            height: fill.1,
            blur: BACKGROUND_BLUR,
            opacity,
            ..layer(LayerKey::Behind(clip.id), paint.clone())
        });
    }
    let base = match whole {
        true if ratio > 1.0 => (1.0, 1.0 / ratio),
        true => (ratio, 1.0),
        false => fill,
    };
    let (w, h) = (base.0 * clip.framing.scale, base.1 * clip.framing.scale);
    layers.push(Layer {
        x: centre(clip.framing.x, w),
        y: centre(clip.framing.y, h),
        width: w,
        height: h,
        opacity,
        ..layer(LayerKey::Clip(clip.id), paint)
    });
}

/// Where the middle of a picture goes so that the point `aim` of it is as near the middle of the frame
/// as it can be without showing an empty edge.
fn centre(aim: f32, size: f32) -> f32 {
    let room = ((size - 1.0) / 2.0).max(0.0);
    0.5 + ((0.5 - aim) * size).clamp(-room, room)
}

/// 0 to 1 over the first `length` frames.
fn fade(since: Frames, length: Frames) -> f32 {
    if length.0 <= 0 {
        1.0
    } else {
        (since.0 as f32 / length.0 as f32).clamp(0.0, 1.0)
    }
}

/// 1 to 0 over the last `length` frames. The last frame shown is exactly 0, as the first frame of a fade
/// in is, so a fade really reaches black.
fn fade_out(left: Frames, length: Frames) -> f32 {
    fade(left - Frames(1), length)
}

// ---- Effects ----

fn effect(item: &Item, placed: &PlacedItem, frame: Frames, rate: Rate, layers: &mut Vec<Layer>) {
    let since = frame - placed.from;
    let left = placed.to - frame;
    match &item.what {
        What::Zoom {
            amount,
            x,
            y,
            arrive,
            leave,
            ease,
        } => {
            let along = eased(fade(since, *arrive), *ease)
                .min(eased(fade_out(left, *leave), Ease::Soft).max(0.0));
            zoom_into(layers, 1.0 + (amount - 1.0) * along, *x, *y, (0.0, 0.0));
        }
        What::Shake { strength } => {
            // Strong at first, then it settles. A little larger, so no edge ever shows.
            let seconds = since.seconds(rate) as f32;
            let length = (placed.to - placed.from).seconds(rate) as f32;
            let reach = 0.012 * strength * (1.0 - seconds / length.max(0.01)).clamp(0.0, 1.0);
            let moved = (
                (seconds * 61.0).sin() * reach,
                (seconds * 47.0 + 1.0).sin() * reach,
            );
            zoom_into(layers, 1.0 + 2.0 * 0.012 * strength, 0.5, 0.5, moved);
        }
        What::Flash { strength } => {
            let gone = since.0 as f32 / (placed.to - placed.from).0.max(1) as f32;
            let opacity = strength.clamp(0.0, 1.0) * (1.0 - gone).powi(2);
            layers.push(Layer {
                opacity,
                ..layer(
                    LayerKey::Item(item.id),
                    Paint::Colour {
                        colour: "#ffffff".into(),
                    },
                )
            });
        }
        What::Black { arrive, leave } => {
            let opacity = eased(fade(since, *arrive).min(fade_out(left, *leave)), Ease::Soft);
            layers.push(Layer {
                opacity,
                ..layer(
                    LayerKey::Item(item.id),
                    Paint::Colour {
                        colour: "#000000".into(),
                    },
                )
            });
        }
        What::Grey => layers.iter_mut().for_each(|l| l.grey = true),
        What::Cover { place, height } => layers.push(Layer {
            x: place.x,
            y: place.y,
            width: place.width,
            height: *height,
            blur: BACKGROUND_BLUR,
            ..layer(LayerKey::Item(item.id), Paint::BlurBox)
        }),
        _ => {}
    }
}

/// Grow everything drawn so far around a point of the frame, keeping the frame full.
fn zoom_into(layers: &mut [Layer], amount: f32, x: f32, y: f32, moved: (f32, f32)) {
    let half = 0.5 / amount.max(0.01);
    let (x, y) = if amount > 1.0 {
        (x.clamp(half, 1.0 - half), y.clamp(half, 1.0 - half))
    } else {
        (0.5, 0.5)
    };
    for l in layers {
        l.x = 0.5 + (l.x - x) * amount + moved.0;
        l.y = 0.5 + (l.y - y) * amount + moved.1;
        l.width *= amount;
        l.height *= amount;
    }
}

/// `p` goes from 0 to 1. The answer does too, apart from a small overshoot.
fn eased(p: f32, ease: Ease) -> f32 {
    match ease {
        Ease::Straight => p,
        Ease::Soft => p * p * (3.0 - 2.0 * p),
        Ease::Overshoot => {
            let q = p - 1.0;
            1.0 + 2.7 * q * q * q + 1.7 * q * q
        }
    }
}

// ---- Pictures and words on top ----

fn thing_on_top(
    project: &Project,
    t: &Timeline,
    item: &Item,
    placed: &PlacedItem,
    frame: Frames,
) -> Option<Layer> {
    let since = frame - placed.from;
    let key = LayerKey::Item(item.id);
    let (mut l, place, enter, leave) = match &item.what {
        What::Picture {
            media,
            from,
            place,
            crop,
            enter,
            leave,
            ..
        } => {
            let file = project.media(*media)?;
            let (width, height) = file.kind.size()?;
            let at = *from + t.rate.footage(since, 100);
            let paint = match file.kind {
                MediaKind::Image { .. } => Paint::Image { media: *media },
                MediaKind::Loop { length, .. } => Paint::Loop {
                    media: *media,
                    at: Ticks(at.0.rem_euclid(length.0.max(1))),
                },
                _ => Paint::Video {
                    media: *media,
                    at,
                    speed_percent: 100,
                },
            };
            let tall = place.width * t.shape.ratio() * height as f32 / width.max(1) as f32;
            (
                Layer {
                    height: tall,
                    crop: *crop,
                    ..layer(key, paint)
                },
                place,
                enter,
                leave,
            )
        }
        What::Text {
            text,
            look,
            place,
            enter,
            leave,
        } => {
            let paint = Paint::Text {
                text: text.clone(),
                look: look.clone(),
                highlight: None,
            };
            (
                Layer {
                    height: 0.0,
                    ..layer(key, paint)
                },
                place,
                enter,
                leave,
            )
        }
        _ => return None,
    };
    (l.x, l.y, l.width, l.turn, l.opacity) =
        (place.x, place.y, place.width, place.turn, place.opacity);
    move_in_or_out(&mut l, enter, fade(since, enter.length), since, t.rate);
    move_in_or_out(
        &mut l,
        leave,
        fade_out(placed.to - frame, leave.length),
        since,
        t.rate,
    );
    if l.height > 0.0 {
        l.width *= l.scale;
        l.height *= l.scale;
        l.scale = 1.0;
    }
    Some(l)
}

/// `there` is 0 when the thing is away and 1 when it is in its place.
fn move_in_or_out(l: &mut Layer, motion: &Motion, there: f32, since: Frames, rate: Rate) {
    if motion.kind == MotionKind::None || there >= 1.0 {
        return;
    }
    let away = 1.0 - eased(there, Ease::Soft);
    l.opacity *= (there * 2.0).min(1.0);
    match motion.kind {
        MotionKind::None => {}
        MotionKind::Fade => l.opacity *= there.max(0.5),
        MotionKind::Pop => l.scale *= 0.6 + 0.4 * eased(there, Ease::Overshoot),
        MotionKind::SlideLeft => l.x += 0.25 * away,
        MotionKind::SlideRight => l.x -= 0.25 * away,
        MotionKind::SlideUp => l.y += 0.2 * away,
        MotionKind::SlideDown => l.y -= 0.2 * away,
        MotionKind::Shake => {
            let seconds = since.seconds(rate) as f32;
            l.x += 0.012 * away * (seconds * 61.0).sin();
            l.turn += 2.0 * away * (seconds * 47.0).sin();
        }
    }
}

fn caption_layer(t: &Timeline, captions: &[Caption], frame: Frames) -> Option<Layer> {
    let after = captions.partition_point(|c| c.from <= frame);
    let caption = captions
        .get(after.checked_sub(1)?)
        .filter(|c| frame < c.to)?;
    let style = &t.captions;
    let bold = style.look != CaptionLook::Clean;
    let size = if bold { 0.075 } else { 0.06 } * f32::from(style.size_percent) / 100.0;
    let look = TextLook {
        bold,
        size,
        ..TextLook::default()
    };
    let said = caption
        .words
        .iter()
        .rposition(|w| w.from <= frame)
        .unwrap_or(0);
    let highlight = (style.look == CaptionLook::HighlightWord).then(|| Highlight {
        word: said,
        colour: HIGHLIGHT.into(),
    });
    let y = match style.place {
        CaptionPlace::Low => 0.85,
        CaptionPlace::Middle => 0.5,
        CaptionPlace::High => 0.15,
    };
    Some(Layer {
        y,
        width: 0.84,
        height: 0.0,
        ..layer(
            LayerKey::Caption,
            Paint::Text {
                text: caption.text(),
                look,
                highlight,
            },
        )
    })
}
