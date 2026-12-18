//! What is on screen at one frame, as a plain list from back to front. The page, the graphics card and
//! the processor all draw from this list, so the preview and the export cannot disagree. All easing,
//! fades and shakes are worked out here; whoever draws only places rectangles.

use serde::{Deserialize, Serialize};

use crate::animation::{Animated, brace_moves};
use crate::captions::Caption;
use crate::chat;
use crate::creative::*;
use crate::layout::{Layout, PlacedItem};
use crate::library::Library;
use crate::pose::{FLINCH_FRAMES, TimedMove, pose_at};
use crate::project::*;
use crate::split;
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
    /// The part of the picture that is shown. It fills the box (`width` by `height`), which has its
    /// shape, so a crop never stretches.
    pub crop: Crop,
    /// How far to blur, as a part of the frame's height.
    pub blur: f32,
    pub grey: bool,
    /// Nothing outside this box of the frame is drawn: a split's cell. None: the whole frame.
    #[serde(default)]
    pub window: Option<Rect>,
    /// Rounded corners of the window, as a part of the frame's height.
    #[serde(default)]
    pub round: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LayerKey {
    Clip(ClipId),
    /// The blurred copy behind a clip that does not fill the frame.
    Behind(ClipId),
    Item(ItemId),
    Caption,
    /// One cell of a split: the picture in it.
    Cell(ItemId, u8),
    /// The blurred copy behind a cell's picture.
    CellBehind(ItemId, u8),
    /// One line of a chat.
    Line(ItemId, u16),
    /// The words in a character's speech bubble.
    BubbleText(ItemId),
    /// The shape behind them, with its tail.
    Bubble(ItemId),
    /// A face and drops drawn over a picture that moves.
    Decor(ItemId),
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
        /// A first word in its own colour, such as a chat name: `(words, "#rrggbb")`.
        #[serde(default)]
        lead: Option<(String, String)>,
        /// Never wraps; the box is as wide as the words (at most `Layer::width`).
        #[serde(default)]
        one_line: bool,
        /// Rounded corners of the background, as a part of the line's height.
        #[serde(default)]
        round: f32,
    },
    /// A character, drawn by `crates/draw` from the project's figure and this pose. The box is
    /// square on screen.
    Figure {
        figure: FigureId,
        pose: Pose,
    },
    Prop {
        kind: PropKind,
        pose: Pose,
    },
    /// The shape behind a character's words, drawn by `crates/draw` (`draw_bubble`). The layer's box
    /// is the whole picture; `body` is `[left, top, width, height]` of the part that holds the words
    /// and `tip` is where the tail ends, both as parts of that picture. The words are the layer in
    /// front (`LayerKey::BubbleText`).
    Bubble {
        kind: BubbleKind,
        body: [f32; 4],
        tip: (f32, f32),
    },
    /// A face and drops over a picture of the person's own, in the picture's box: draw it as a figure
    /// with no parts and this face (`Figure { parts: [], face, picture: None, .. }`) in this pose.
    /// The turn and squash of the picture are already in its layer, so the pose has none.
    Decor {
        face: Option<Face>,
        pose: Pose,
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
    layers_at_in(project, None, t, layout, captions, frame)
}

/// `layers_at` that can also read what the app worked out from the files: the real chat of a
/// recording, for a `What::Chat` that takes its lines from it. Without a library those lines are
/// left out.
pub fn layers_at_in(
    project: &Project,
    library: Option<&Library>,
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
    // What animation changes at this frame: copies of the few things it touches.
    let anim = Animated::at(t, layout, frame);
    let item_of = |p: &PlacedItem| -> &Item { anim.items.get(&p.id).unwrap_or(&t.items[p.index]) };

    // The split on screen, if any: the one on the highest row. It takes the main picture's place.
    let split = items
        .iter()
        .rev()
        .find_map(|p| split::state(item_of(p), p, frame).map(|st| (*p, st)));
    let main_shows = showing(LaneKind::Main);
    if main_shows && split.is_none_or(|(_, st)| st.keeps_full_main()) {
        main_picture(project, t, layout, frame, &anim, &mut layers);
    }
    let mut cells: Option<(ItemId, Vec<Rect>, f32)> = None;
    if let Some((placed, st)) = split {
        let item = item_of(placed);
        split::cells_at(
            project,
            t,
            layout,
            frame,
            &anim,
            item,
            placed,
            &st,
            main_shows,
            &mut layers,
        );
        let round = match &item.what {
            What::Split { cells, .. } => cells.first().map_or(0.0, |c| c.round),
            _ => 0.0,
        };
        cells = Some((item.id, split::boxes(item, &st), round));
    }
    // Effects change the main picture only, never the words or pictures on top of it.
    for placed in items
        .iter()
        .filter(|p| t.items[p.index].lane == LaneKind::Effects)
    {
        effect(item_of(placed), placed, frame, t.rate, &mut layers);
    }
    for lane in [LaneKind::Overlay, LaneKind::Text] {
        for placed in items.iter().filter(|p| t.items[p.index].lane == lane) {
            let item = item_of(placed);
            // Counted inside the cell and cut by it. A split that is not showing shows nothing.
            let mut cell = None;
            if let Some((split, n)) = item.inside {
                cell = cells
                    .as_ref()
                    .filter(|(id, _, _)| *id == split)
                    .and_then(|(_, boxes, _)| boxes.get(usize::from(n)))
                    .copied();
                // A cell with no room (pushed out) shows nothing of what is in it.
                if cell.is_none_or(|c| c.width <= 1e-4 || c.height <= 1e-4) {
                    continue;
                }
            }
            let mut made = thing_on_top(project, library, t, layout, item, placed, frame, cell);
            if let Some(cell) = &cell {
                let round = cells.as_ref().map_or(0.0, |c| c.2);
                for l in &mut made {
                    // A bubble was made inside the cell already, from the character's place there.
                    if matches!(l.key, LayerKey::Bubble(_) | LayerKey::BubbleText(_)) {
                        l.window = Some(*cell);
                        l.round = round;
                    } else {
                        into_cell(l, cell, round);
                    }
                }
            }
            layers.extend(made);
        }
    }
    if showing(LaneKind::Captions) {
        layers.extend(caption_layer(t, captions, frame));
    }
    layers
}

/// Move a layer made for the full frame into a cell: its place and size are now parts of the cell.
fn into_cell(l: &mut Layer, cell: &Rect, round: f32) {
    l.x = cell.x + l.x * cell.width;
    l.y = cell.y + l.y * cell.height;
    l.width *= cell.width;
    l.height *= cell.width;
    if let Paint::Text { look, .. } = &mut l.paint {
        look.size *= cell.width;
    }
    l.window = Some(*cell);
    l.round = round;
}

pub(crate) fn layer(key: LayerKey, paint: Paint) -> Layer {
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
        window: None,
        round: 0.0,
    }
}

/// What to draw for a main clip at footage time `at`.
pub(crate) fn paint_of(clip: &Clip, kind: &MediaKind, media: MediaId, at: Ticks) -> Paint {
    match (&clip.source, kind) {
        (Source::Freeze { at, .. }, _) => Paint::Frozen { media, at: *at },
        (_, MediaKind::Image { .. }) => Paint::Image { media },
        (_, MediaKind::Loop { length, .. }) => Paint::Loop {
            media,
            at: Ticks(at.0.rem_euclid(length.0.max(1))),
        },
        _ => Paint::Video {
            media,
            at,
            speed_percent: clip.speed_percent,
        },
    }
}

/// What to draw for a picture, a gif or a video put on top or in a cell, at file time `at`.
pub(crate) fn paint_for_media(kind: &MediaKind, media: MediaId, at: Ticks, speed: u32) -> Paint {
    match kind {
        MediaKind::Image { .. } => Paint::Image { media },
        MediaKind::Loop { length, .. } => Paint::Loop {
            media,
            at: Ticks(at.0.rem_euclid(length.0.max(1))),
        },
        _ => Paint::Video {
            media,
            at,
            speed_percent: speed,
        },
    }
}

// ---- The main video ----

fn main_picture(
    project: &Project,
    t: &Timeline,
    layout: &Layout,
    frame: Frames,
    anim: &Animated,
    layers: &mut Vec<Layer>,
) {
    let Some(placed) = layout.clip_at(frame) else {
        return;
    };
    let clip = anim.clips.get(&placed.id).unwrap_or(&t.main[placed.index]);
    let at = clip.footage_at(frame - placed.from, t.rate);
    let Some(media) = clip.media().and_then(|id| project.media(id)) else {
        return;
    };
    let Some((width, height)) = media.kind.size() else {
        return;
    };
    let paint = paint_of(clip, &media.kind, media.id, at);
    let opacity =
        fade(frame - placed.from, clip.fade_in).min(fade_out(placed.to - frame, clip.fade_out));
    // How wide the shown part is compared to the frame, when both are equally high. The crop makes
    // the shown part, so the box takes its shape and nothing is stretched.
    let ratio = clip.crop.aspect(width, height) / t.shape.ratio();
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
            crop: clip.crop,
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
        crop: clip.crop,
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
pub(crate) fn fade(since: Frames, length: Frames) -> f32 {
    if length.0 <= 0 {
        1.0
    } else {
        (since.0 as f32 / length.0 as f32).clamp(0.0, 1.0)
    }
}

/// 1 to 0 over the last `length` frames. The last frame shown is exactly 0, as the first frame of a fade
/// in is, so a fade really reaches black.
pub(crate) fn fade_out(left: Frames, length: Frames) -> f32 {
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
        if let Some(w) = &mut l.window {
            *w = Rect {
                x: 0.5 + (w.x - x) * amount + moved.0,
                y: 0.5 + (w.y - y) * amount + moved.1,
                width: w.width * amount,
                height: w.height * amount,
            };
            l.round *= amount;
        }
    }
}

/// `p` goes from 0 to 1. The answer does too, apart from a small overshoot.
pub(crate) fn eased(p: f32, ease: Ease) -> f32 {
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

#[allow(clippy::too_many_arguments)]
fn thing_on_top(
    project: &Project,
    library: Option<&Library>,
    t: &Timeline,
    layout: &Layout,
    item: &Item,
    placed: &PlacedItem,
    frame: Frames,
    cell: Option<Rect>,
) -> Vec<Layer> {
    let since = frame - placed.from;
    let key = LayerKey::Item(item.id);
    let ratio = t.shape.ratio();
    let fps = 1.0 / Frames(1).seconds(t.rate).max(1e-9) as f32;
    // How far the whole body has moved (own units), and the turn and squash of a moving picture.
    let mut shift = (0.0f32, 0.0f32);
    let mut whole = (0.0f32, 1.0f32, 1.0f32);
    let mut decor: Option<(Option<Face>, Pose)> = None;
    let (mut l, place, enter, leave, path) = match &item.what {
        What::Picture {
            media,
            from,
            place,
            crop,
            enter,
            leave,
            path,
            moves,
            face,
            ..
        } => {
            let Some(file) = project.media(*media) else {
                return Vec::new();
            };
            let Some((width, height)) = file.kind.size() else {
                return Vec::new();
            };
            let at = *from + t.rate.footage(since, 100);
            let paint = paint_for_media(&file.kind, *media, at, 100);
            // The box has the shape of the shown part, so a crop never stretches the picture.
            let tall = place.width * ratio / crop.aspect(width, height);
            let mut timed = timed_moves(moves, t, layout, placed);
            timed.extend(brace_moves(t, layout, item.id, placed.from));
            if !timed.is_empty() || face.is_some() {
                let (shown, drawn) = match face {
                    Some((f, e)) => (*e, Some(f.clone())),
                    None => (Expression::Calm, None),
                };
                let m = pose_at(shown, false, None, &timed, since.0, fps, item.id.0);
                shift = m.shift;
                whole = (m.pose.turn, m.pose.stretch_x, m.pose.stretch_y);
                if drawn.is_some() || !m.pose.drops.is_empty() {
                    let pose = Pose {
                        turn: 0.0,
                        stretch_x: 1.0,
                        stretch_y: 1.0,
                        ..m.pose
                    };
                    decor = Some((drawn, pose));
                }
            }
            (
                Layer {
                    height: tall,
                    crop: *crop,
                    ..layer(key, paint)
                },
                place,
                enter,
                leave,
                path.as_slice(),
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
                lead: None,
                one_line: false,
                round: 0.0,
            };
            (
                Layer {
                    height: 0.0,
                    ..layer(key, paint)
                },
                place,
                enter,
                leave,
                &[][..],
            )
        }
        What::Character {
            figure,
            place,
            flip,
            face,
            faces,
            moves,
            path,
            enter,
            leave,
            ..
        } => {
            let shown = faces
                .iter()
                .filter_map(|(a, e)| layout.frame_of_anchor(t, a).map(|f| (f, *e)))
                .filter(|(f, _)| *f <= frame)
                .max_by_key(|(f, _)| *f)
                .map_or(*face, |(_, e)| e);
            let figure_art = project.figures.iter().find(|f| f.id == *figure);
            let mut timed = timed_moves(moves, t, layout, placed);
            timed.extend(brace_moves(t, layout, item.id, placed.from));
            let m = pose_at(shown, *flip, figure_art, &timed, since.0, fps, item.id.0);
            shift = m.shift;
            let pose = m.pose;
            (
                Layer {
                    height: place.width * ratio,
                    ..layer(
                        key,
                        Paint::Figure {
                            figure: *figure,
                            pose,
                        },
                    )
                },
                place,
                enter,
                leave,
                path.as_slice(),
            )
        }
        What::Prop {
            kind,
            place,
            moves,
            enter,
            leave,
        } => {
            let mut timed = timed_moves(moves, t, layout, placed);
            timed.extend(brace_moves(t, layout, item.id, placed.from));
            let m = pose_at(
                Expression::Calm,
                false,
                None,
                &timed,
                since.0,
                fps,
                item.id.0,
            );
            shift = m.shift;
            (
                Layer {
                    height: place.width * ratio,
                    ..layer(
                        key,
                        Paint::Prop {
                            kind: *kind,
                            pose: m.pose,
                        },
                    )
                },
                place,
                enter,
                leave,
                &[][..],
            )
        }
        What::Chat { .. } => {
            return chat::layers(library, t, layout, item, placed, frame);
        }
        _ => return Vec::new(),
    };
    let (x, y, width, turn) = along(path, since, place);
    (l.x, l.y, l.width, l.turn, l.opacity) = (x, y, width, turn, place.opacity);
    if !path.is_empty() && l.height > 0.0 {
        // The size on the path changes the box, which has the shape it had.
        let before = place.width.max(1e-6);
        l.height *= width / before;
    }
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
    l.x += shift.0 * l.width / 2.0;
    l.y += shift.1 * l.height / 2.0;
    l.turn += whole.0;
    l.width *= whole.1;
    l.height *= whole.2;
    let mut out = vec![l];
    if let Some((face, pose)) = decor {
        let on = out[0].clone();
        out.push(Layer {
            crop: Crop::default(),
            blur: 0.0,
            ..Layer {
                paint: Paint::Decor { face, pose },
                key: LayerKey::Decor(item.id),
                ..on
            }
        });
    }
    if let What::Character {
        say: Some(bubble), ..
    } = &item.what
        && let Some(from) = layout.frame_of_anchor(t, &bubble.from)
        && from <= frame
        && frame < from + bubble.length
    {
        let (cx, cy, ch, opacity) = (out[0].x, out[0].y, out[0].height, out[0].opacity);
        // In a cell the bubble is made there, from where the character stands there, with everything
        // (words, padding, tail) scaled by the cell's width like the rest: it keeps its proportions.
        let (area, s) = match &cell {
            Some(c) => (*c, c.width),
            None => (Rect::FULL, 1.0),
        };
        let here = (area.x + cx * area.width, area.y + cy * area.height, ch * s);
        out.extend(bubble_layers(
            item.id, bubble, here, opacity, ratio, area, s,
        ));
    }
    out
}

/// The shape and the words of a speech bubble above a character at `(x, y)` whose box is `height` high.
/// The size of the words is worked out from how many characters there are (the words are drawn
/// later), so the shape is the same in the preview and the export: a line is at most 0.38 of the frame
/// wide, and the shape is a little larger than the words. The tail ends on the character's head.
fn bubble_layers(
    id: ItemId,
    bubble: &Bubble,
    (cx, cy, ch): (f32, f32, f32),
    opacity: f32,
    ratio: f32,
    area: Rect,
    s: f32,
) -> [Layer; 2] {
    // `s` is 1 on the full frame; in a cell every length is multiplied by it (the cell's width), so the
    // shape has the same proportions on the screen. `area` is where it must stay.
    let size = 0.05 * s;
    let widest = 0.38 * s;
    let across = 0.55 * size / ratio;
    let all = bubble.text.chars().count().max(1) as f32 * across;
    let text_w = all.min(widest);
    let lines = (all / widest).ceil().max(1.0);
    let (bw, bh) = (text_w + 0.05 * s, lines * size * 1.25 + 0.035 * s);
    let edge = 0.01 * s;
    let lean = if cx < area.x + area.width / 2.0 {
        0.12 * s
    } else {
        -0.12 * s
    };
    let (lo, hi) = (area.x + bw / 2.0 + edge, area.right() - bw / 2.0 - edge);
    let top_least = area.y + bh / 2.0 + edge;
    let above = cy - ch / 2.0 - bh / 2.0 - 0.03 * s;
    // With no room above the head, the bubble goes beside it, as high as it can, still inside.
    let (mut bx, by) = if above >= top_least {
        (cx + lean, above)
    } else {
        let half_across = ch / ratio / 2.0;
        let on = |side: f32| {
            let x = (cx + side * (half_across + bw / 2.0 + 0.01 * s)).clamp(lo.min(hi), hi.max(lo));
            let overlap = ((x + bw / 2.0).min(cx + half_across)
                - (x - bw / 2.0).max(cx - half_across))
            .max(0.0);
            (x, overlap)
        };
        let (right, left) = (on(1.0), on(-1.0));
        (if right.1 <= left.1 { right.0 } else { left.0 }, top_least)
    };
    bx = bx.clamp(lo.min(hi), hi.max(lo));
    let tip = (cx, cy - ch * 0.3);
    let margin = 0.01 * s;
    let left = (bx - bw / 2.0).min(tip.0) - margin;
    let top = (by - bh / 2.0).min(tip.1) - margin;
    let right = (bx + bw / 2.0).max(tip.0) + margin;
    let bottom = (by + bh / 2.0).max(tip.1) + margin;
    let (pw, ph) = (right - left, bottom - top);
    let shape = Layer {
        x: (left + right) / 2.0,
        y: (top + bottom) / 2.0,
        width: pw,
        height: ph,
        opacity,
        ..layer(
            LayerKey::Bubble(id),
            Paint::Bubble {
                kind: bubble.kind,
                body: [
                    (bx - bw / 2.0 - left) / pw,
                    (by - bh / 2.0 - top) / ph,
                    bw / pw,
                    bh / ph,
                ],
                tip: ((tip.0 - left) / pw, (tip.1 - top) / ph),
            },
        )
    };
    let words = Layer {
        x: bx,
        y: by,
        width: text_w + 0.02 * s,
        height: 0.0,
        opacity,
        ..layer(
            LayerKey::BubbleText(id),
            Paint::Text {
                text: bubble.text.clone(),
                look: TextLook {
                    bold: true,
                    size,
                    colour: "#000000".into(),
                    outline: None,
                    background: None,
                    ..TextLook::default()
                },
                highlight: None,
                lead: None,
                one_line: false,
                round: 0.0,
            },
        )
    };
    [shape, words]
}

/// The moves of a thing with their times worked out, in frames after it starts.
fn timed_moves(
    moves: &[Move],
    t: &Timeline,
    layout: &Layout,
    placed: &PlacedItem,
) -> Vec<TimedMove> {
    let length = (placed.to - placed.from).0;
    moves
        .iter()
        .map(|m| {
            let frame = |a: &Anchor| layout.frame_of_anchor(t, a).map(|f| (f - placed.from).0);
            let from = frame(&m.from).unwrap_or(0).max(0);
            // A flinch is over in a moment unless it is given an end.
            let default_end = if m.kind == MoveKind::Flinch {
                from + FLINCH_FRAMES
            } else {
                length
            };
            TimedMove {
                kind: m.kind,
                from,
                until: m
                    .until
                    .as_ref()
                    .and_then(frame)
                    .unwrap_or(default_end)
                    .min(length),
                strength: m.strength,
                speed: m.speed.clamp(0.25, 4.0),
                angle: m.angle,
            }
        })
        .collect()
}

/// Where a thing is `since` frames after it starts: its own place, or on its path. Between two keys
/// it eases; before the first and after the last it stays. Returns x, y, width and turn.
fn along(path: &[Key], since: Frames, place: &Place) -> (f32, f32, f32, f32) {
    let (Some(first), Some(last)) = (path.first(), path.last()) else {
        return (place.x, place.y, place.width, place.turn);
    };
    let at = |k: &Key| (k.x, k.y, k.size, k.turn);
    if since <= first.at {
        return at(first);
    }
    if since >= last.at {
        return at(last);
    }
    let next = path.partition_point(|k| k.at <= since);
    let (a, b) = (&path[next - 1], &path[next]);
    let p = eased(
        (since - a.at).0 as f32 / ((b.at - a.at).0.max(1)) as f32,
        Ease::Soft,
    );
    let mix = |u: f32, v: f32| u + (v - u) * p;
    (
        mix(a.x, b.x),
        mix(a.y, b.y),
        mix(a.size, b.size),
        mix(a.turn, b.turn),
    )
}

/// The topmost thing at a point of the frame (x, y as parts of it), for clicking in the picture.
/// Gives the place in `layers`. Skips the blurred copies behind pictures, captions and full-frame
/// colour (a flash, a split's background). Ignores turns. A line of words has no height in the
/// list, so its band is its text size.
pub fn layer_under(layers: &[Layer], x: f32, y: f32) -> Option<usize> {
    layers.iter().rposition(|l| {
        if matches!(
            l.key,
            LayerKey::Behind(_) | LayerKey::CellBehind(..) | LayerKey::Caption
        ) || l.opacity <= 0.0
        {
            return false;
        }
        if matches!(l.paint, Paint::Colour { .. }) && l.window.is_none() {
            return false;
        }
        if l.window.is_some_and(|w| !w.contains(x, y)) {
            return false;
        }
        let half_height = match &l.paint {
            Paint::Text { look, .. } => look.size * 0.7,
            _ => l.height / 2.0,
        };
        (x - l.x).abs() <= l.width / 2.0 && (y - l.y).abs() <= half_height
    })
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
                lead: None,
                one_line: false,
                round: 0.0,
            },
        )
    })
}
