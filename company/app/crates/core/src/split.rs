//! Split screen and crop maths, in one place so the tests can pin the numbers. The rule: **the
//! cropped part fills its box**. A layer's box takes the crop's own shape, so the picture is never
//! stretched; whatever sticks out of the box is cut by the layer's `window`.

use crate::creative::*;
use crate::layers::{Layer, LayerKey, Paint, eased, fade, fade_out, layer, paint_of};
use crate::layout::{Layout, PlacedItem};
use crate::project::*;
use crate::time::Frames;

/// Blur of the copy behind a picture that does not fill its box (a part of the frame's height).
pub const BEHIND_BLUR: f32 = 0.04;

/// The size (width, height, as parts of the frame) of a picture whose shown part has width / height
/// `aspect` when it fills the box `b` (`Fill`) or sits whole inside it (`Whole`). `ratio` is the
/// frame's width over height. Worked out so that `width * ratio / height == aspect` exactly: nothing
/// is stretched.
pub fn size_in_box(aspect: f32, b: &Rect, ratio: f32, whole: bool) -> (f32, f32) {
    let box_aspect = b.width * ratio / b.height.max(1e-6);
    let wide = aspect > box_aspect;
    // `wide` fills the height and sticks out at the sides, unless it is to be shown whole.
    if wide != whole {
        (b.height * aspect / ratio, b.height)
    } else {
        (b.width, b.width * ratio / aspect)
    }
}

/// How a split looks at one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    pub kind: SplitMove,
    /// 0 when the split has just begun or is just over (the frame looks like no split), 1 when it
    /// is settled. Eased.
    pub p: f32,
}

impl State {
    /// Whether the full-frame main picture still shows behind the cells.
    pub fn keeps_full_main(&self) -> bool {
        self.kind == SplitMove::Fade && self.p < 1.0
    }
}

pub fn state(item: &Item, placed: &PlacedItem, frame: Frames) -> Option<State> {
    let What::Split {
        enter,
        leave,
        length_in,
        length_out,
        ..
    } = &item.what
    else {
        return None;
    };
    let a_in = fade(frame - placed.from, *length_in);
    let a_out = fade_out(placed.to - frame, *length_out);
    let (kind, along) = if a_in < 1.0 && a_in <= a_out {
        (*enter, a_in)
    } else if a_out < 1.0 {
        (*leave, a_out)
    } else {
        (SplitMove::Cut, 1.0)
    };
    let p = if kind == SplitMove::Cut {
        1.0
    } else {
        eased(along, Ease::Soft)
    };
    Some(State { kind, p })
}

/// The box a cell has right now.
pub fn cell_box(cell: &Cell, st: &State) -> Rect {
    let b = cell.box_;
    let main = cell.source == CellSource::Main;
    match st.kind {
        SplitMove::Cut | SplitMove::Fade => b,
        SplitMove::Slide if main => Rect::lerp(Rect::FULL, b, st.p),
        SplitMove::Slide => Rect::lerp(off_screen(&b), b, st.p),
        // A cell that already has the whole frame stays; every other one grows from its corner.
        SplitMove::Grow if b == Rect::FULL => b,
        SplitMove::Grow => Rect::lerp(corner_point(&b), b, st.p),
    }
}

/// The same box shifted out of the frame, to the side it is nearest.
fn off_screen(b: &Rect) -> Rect {
    let near = [b.x, 1.0 - b.right(), b.y, 1.0 - b.bottom()];
    let side = (0..4)
        .min_by(|i, j| near[*i].total_cmp(&near[*j]))
        .unwrap_or(0);
    match side {
        0 => Rect { x: -b.width, ..*b },
        1 => Rect { x: 1.0, ..*b },
        2 => Rect { y: -b.height, ..*b },
        _ => Rect { y: 1.0, ..*b },
    }
}

/// A point at the corner of the box that is nearest a corner of the frame.
fn corner_point(b: &Rect) -> Rect {
    let (cx, cy) = b.centre();
    Rect {
        x: if cx < 0.5 { b.x } else { b.right() },
        y: if cy < 0.5 { b.y } else { b.bottom() },
        width: 0.0,
        height: 0.0,
    }
}

/// Every cell's box now, for things that sit inside cells.
pub fn boxes(item: &Item, st: &State) -> Vec<Rect> {
    match &item.what {
        What::Split { cells, .. } => cells.iter().map(|c| cell_box(c, st)).collect(),
        _ => Vec::new(),
    }
}

/// The layers of a split: its background, then each cell from the first. Not the things inside.
#[allow(clippy::too_many_arguments)]
pub fn cells_at(
    project: &Project,
    t: &Timeline,
    layout: &Layout,
    frame: Frames,
    anim: &crate::animation::Animated,
    item: &Item,
    placed: &PlacedItem,
    st: &State,
    main_shows: bool,
    layers: &mut Vec<Layer>,
) {
    let What::Split {
        cells, background, ..
    } = &item.what
    else {
        return;
    };
    let show = if st.kind == SplitMove::Fade {
        st.p
    } else {
        1.0
    };
    let ratio = t.shape.ratio();
    layers.push(Layer {
        opacity: show,
        ..layer(
            LayerKey::Item(item.id),
            Paint::Colour {
                colour: background.clone(),
            },
        )
    });
    for (n, cell) in cells.iter().enumerate() {
        let n = n as u8;
        let b = cell_box(&cells[usize::from(n)], st);
        if b.width <= 1e-4 || b.height <= 1e-4 {
            continue;
        }
        let window = Some(b);
        let round = cell.round;
        match &cell.source {
            CellSource::Colour(colour) => layers.push(Layer {
                x: b.centre().0,
                y: b.centre().1,
                width: b.width,
                height: b.height,
                opacity: show,
                window,
                round,
                ..layer(
                    LayerKey::Cell(item.id, n),
                    Paint::Colour {
                        colour: colour.clone(),
                    },
                )
            }),
            CellSource::Main => {
                if !main_shows {
                    continue;
                }
                let Some(placed_clip) = layout.clip_at(frame) else {
                    continue;
                };
                let clip = anim
                    .clips
                    .get(&placed_clip.id)
                    .unwrap_or(&t.main[placed_clip.index]);
                let Some(file) = clip.media().and_then(|id| project.media(id)) else {
                    continue;
                };
                let Some((w, h)) = file.kind.size() else {
                    continue;
                };
                let at = clip.footage_at(frame - placed_clip.from, t.rate);
                let paint = paint_of(clip, &file.kind, file.id, at);
                // At the start of a squeeze the cell shows what the clip shows full frame.
                let settled = clip.crop.then(&cell.crop);
                let crop = match st.kind {
                    SplitMove::Slide => Crop::lerp(&clip.crop, &settled, st.p),
                    _ => settled,
                };
                let opacity = show
                    * fade(frame - placed_clip.from, clip.fade_in)
                        .min(fade_out(placed_clip.to - frame, clip.fade_out));
                push_picture(
                    layers,
                    LayerKey::Cell(item.id, n),
                    LayerKey::CellBehind(item.id, n),
                    paint,
                    (w, h),
                    crop,
                    cell.fit,
                    ratio,
                    b,
                    round,
                    opacity,
                );
            }
            CellSource::Media { media, from } => {
                let Some(file) = project.media(*media) else {
                    continue;
                };
                let Some((w, h)) = file.kind.size() else {
                    continue;
                };
                let at = *from + t.rate.footage(frame - placed.from, 100);
                let paint = crate::layers::paint_for_media(&file.kind, file.id, at, 100);
                push_picture(
                    layers,
                    LayerKey::Cell(item.id, n),
                    LayerKey::CellBehind(item.id, n),
                    paint,
                    (w, h),
                    cell.crop,
                    cell.fit,
                    ratio,
                    b,
                    round,
                    show,
                );
            }
        }
    }
}

/// A picture in a box: the shown part fills the box (or sits whole in it, with a blurred copy behind),
/// centred, cut by the box.
#[allow(clippy::too_many_arguments)]
fn push_picture(
    layers: &mut Vec<Layer>,
    key: LayerKey,
    behind_key: LayerKey,
    paint: Paint,
    (w, h): (u32, u32),
    crop: Crop,
    fit: Fit,
    ratio: f32,
    b: Rect,
    round: f32,
    opacity: f32,
) {
    let aspect = crop.aspect(w, h);
    let box_aspect = b.width * ratio / b.height.max(1e-6);
    let whole = fit == Fit::Whole && (aspect / box_aspect - 1.0).abs() >= 0.01;
    let (cx, cy) = b.centre();
    if whole {
        let (bw, bh) = size_in_box(aspect, &b, ratio, false);
        layers.push(Layer {
            x: cx,
            y: cy,
            width: bw,
            height: bh,
            crop,
            blur: BEHIND_BLUR,
            opacity,
            window: Some(b),
            round,
            ..layer(behind_key, paint.clone())
        });
    }
    let (pw, ph) = size_in_box(aspect, &b, ratio, whole);
    layers.push(Layer {
        x: cx,
        y: cy,
        width: pw,
        height: ph,
        crop,
        opacity,
        window: Some(b),
        round,
        ..layer(key, paint)
    });
}
