//! Animation: values that change over time, as keyframes on the properties of what is on the timeline.
//! A split's cells (each box, crop and round corners, or one `Divide` value for two cells), a clip's
//! crop, and the place, size, turn and opacity of pictures, words, characters, props and chat.
//!
//! The model: `Timeline::animations` holds `Animation { id, target, property, keys }`. A key has a time
//! anchored like everything else (a moment of a clip, so it follows cuts, or a place on the timeline), a
//! value and the ease it arrives with. Between two keys the value is mixed by the ease of the later
//! one; before the first and after the last it holds. `layers_at` asks `Animated::at` for what changed
//! at this frame and draws that, so the preview and the export agree and no drawer knows about it.
//! Deterministic: the same frame gives the same values.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::creative::*;
use crate::layout::{Layout, PlacedItem};
use crate::pose::TimedMove;
use crate::project::*;
use crate::time::Frames;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct AnimationId(pub u32); // shown as a5

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Target {
    Item(ItemId),
    Clip(ClipId),
}

/// One number of the target that can change. Boxes are parts of the frame (x, y of the top left),
/// crops are how much is hidden at a side (0 to 1), round is a part of the frame's height.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Property {
    /// The dividing line of a split of two cells, 0 to 1 across (or down, for top and bottom): 0 is all
    /// cell 2, 1 is all cell 1, and the cell that is left has no width. The gap shrinks to nothing
    /// within 0.05 of either end. Worked out before the single cell properties.
    Divide,
    CellX(u8),
    CellY(u8),
    CellWidth(u8),
    CellHeight(u8),
    CellRound(u8),
    CellCrop(u8, Side),
    /// A place on a picture, words, character, prop or chat: the middle, the width (its size), the
    /// turn in degrees and the opacity.
    PlaceX,
    PlaceY,
    Size,
    Turn,
    Opacity,
    /// The crop of a main clip, or of a picture on top.
    Crop(Side),
}

/// How a value arrives at a key from the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnimEase {
    /// Stays at the old value until the key's time, then jumps.
    Hold,
    Linear,
    Soft,
    /// Fast, a small overshoot (about 3%) and a settle: for a shove.
    Push,
    /// The usual overshoot (about 10%).
    Overshoot,
    /// Pushing against something that resists, then it gives: strains slowly for the first third, speeds
    /// up, reaches the value at 70% of the time and gives a little more, then settles back. Numbers:
    /// p 0.33 gives 0.108, 0.5 gives 0.364, 0.7 gives 1.000, 0.85 gives 1.045 (the most), 1.0 gives 1.
    /// For a shove of 0.35 to 0.6 s.
    Resist,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Keyframe {
    pub at: Anchor,
    pub value: f32,
    pub ease: AnimEase,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Animation {
    pub id: AnimationId,
    pub target: Target,
    pub property: Property,
    pub keys: Vec<Keyframe>,
    /// Things that strain and spring with each push of this animation (see `Brace`).
    #[serde(default)]
    pub braces: Vec<Brace>,
}

/// A thing that is pushed by an animation, such as a character in a cell whose dividing line moves
/// over: every time the value goes up from one key to the next it takes `MoveKind::Brace` over exactly
/// that stretch of time. It is made from the keys, so it stays in step when a key is moved.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Brace {
    pub item: ItemId,
    /// 1 is the normal strength (0 to 3).
    pub strength: f32,
    /// The way it is pushed, in degrees: 0 right, 90 down, 180 left, 270 up.
    pub angle: f32,
}

impl Keyframe {
    pub fn at_frame(frame: i64, value: f32, ease: AnimEase) -> Keyframe {
        Keyframe {
            at: Anchor::Timeline(Frames(frame)),
            value,
            ease,
        }
    }
}

fn back(q: f32, c: f32) -> f32 {
    let r = q - 1.0;
    1.0 + (c + 1.0) * r * r * r + c * r * r
}

impl AnimEase {
    /// `p` goes from 0 to 1; the answer starts at 0 and ends at exactly 1.
    pub fn apply(self, p: f32) -> f32 {
        if p >= 1.0 {
            return 1.0;
        }
        if p <= 0.0 {
            return 0.0;
        }
        match self {
            AnimEase::Hold => 0.0,
            AnimEase::Linear => p,
            AnimEase::Soft => p * p * (3.0 - 2.0 * p),
            AnimEase::Push => back(1.0 - (1.0 - p) * (1.0 - p), 0.9),
            AnimEase::Overshoot => back(p, 1.70158),
            AnimEase::Resist if p < 0.7 => (p / 0.7).powi(3),
            AnimEase::Resist => 1.0 + 0.045 * (std::f32::consts::PI * (p - 0.7) / 0.3).sin(),
        }
    }
}

impl Property {
    /// "divide", "cell 1 width", "cell 2 crop left", "x", "size", "crop top".
    pub fn name(&self) -> String {
        let side = |s: &Side| format!("{s:?}").to_lowercase();
        match self {
            Property::Divide => "divide".into(),
            Property::CellX(n) => format!("cell {} x", n + 1),
            Property::CellY(n) => format!("cell {} y", n + 1),
            Property::CellWidth(n) => format!("cell {} width", n + 1),
            Property::CellHeight(n) => format!("cell {} height", n + 1),
            Property::CellRound(n) => format!("cell {} round", n + 1),
            Property::CellCrop(n, s) => format!("cell {} crop {}", n + 1, side(s)),
            Property::PlaceX => "x".into(),
            Property::PlaceY => "y".into(),
            Property::Size => "size".into(),
            Property::Turn => "turn".into(),
            Property::Opacity => "opacity".into(),
            Property::Crop(s) => format!("crop {}", side(s)),
        }
    }
}

/// An animation as a list for the screen and for Claude: times are frames on the timeline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimationInfo {
    pub id: AnimationId,
    pub target: Target,
    pub property: String,
    /// In time order: frame, value, ease. A key whose moment is gone is left out.
    pub keys: Vec<(Frames, f32, AnimEase)>,
}

impl Timeline {
    pub fn animation(&self, id: AnimationId) -> Option<&Animation> {
        self.animations.iter().find(|a| a.id == id)
    }

    pub fn animations_of(&self, target: Target) -> Vec<&Animation> {
        self.animations
            .iter()
            .filter(|a| a.target == target)
            .collect()
    }
}

/// Where the keys are, in time order (equal times keep their order).
fn resolved(
    animation: &Animation,
    at: &impl Fn(&Anchor) -> Option<Frames>,
) -> Vec<(Frames, f32, AnimEase)> {
    let mut keys: Vec<_> = animation
        .keys
        .iter()
        .filter_map(|k| at(&k.at).map(|f| (f, k.value, k.ease)))
        .collect();
    keys.sort_by_key(|k| k.0);
    keys
}

/// The value at `frame`: held before the first key and after the last.
pub fn value_at(keys: &[(Frames, f32, AnimEase)], frame: Frames) -> Option<f32> {
    let (first, last) = (keys.first()?, keys.last()?);
    if frame <= first.0 {
        return Some(first.1);
    }
    if frame >= last.0 {
        return Some(last.1);
    }
    let next = keys.partition_point(|k| k.0 <= frame);
    let (a, b) = (&keys[next - 1], &keys[next]);
    let p = (frame - a.0).0 as f32 / (b.0 - a.0).0.max(1) as f32;
    Some(a.1 + (b.1 - a.1) * b.2.apply(p))
}

pub fn describe(t: &Timeline, layout: &Layout, animation: &Animation) -> AnimationInfo {
    let resolve = layout.resolver(t);
    AnimationInfo {
        id: animation.id,
        target: animation.target,
        property: animation.property.name(),
        keys: resolved(animation, &resolve),
    }
}

/// Every animation of a target, for "animations of i40".
pub fn animations_of(t: &Timeline, layout: &Layout, target: Target) -> Vec<AnimationInfo> {
    t.animations_of(target)
        .into_iter()
        .map(|a| describe(t, layout, a))
        .collect()
}

/// The braces for one thing, as moves in frames after it starts: one for each stretch between two keys
/// where the value goes up, over exactly that stretch.
pub fn brace_moves(t: &Timeline, layout: &Layout, item: ItemId, starts: Frames) -> Vec<TimedMove> {
    let mut out = Vec::new();
    if t.animations.is_empty() {
        return out;
    }
    let resolve = layout.resolver(t);
    for animation in &t.animations {
        for brace in animation.braces.iter().filter(|b| b.item == item) {
            let keys = resolved(animation, &resolve);
            for pair in keys.windows(2) {
                let ((a, va, _), (b, vb, ease)) = (pair[0], pair[1]);
                if vb > va && b > a && ease != AnimEase::Hold {
                    out.push(TimedMove {
                        kind: MoveKind::Brace,
                        from: (a - starts).0,
                        until: (b - starts).0 + 1,
                        strength: brace.strength,
                        speed: 1.0,
                        angle: brace.angle,
                    });
                }
            }
        }
    }
    out
}

// ---- Applying ----

/// What is changed at one frame: copies of the clip and the things whose numbers are animated.
#[derive(Default)]
pub struct Animated {
    pub items: HashMap<ItemId, Item>,
    pub clips: HashMap<ClipId, Clip>,
}

impl Animated {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.clips.is_empty()
    }

    pub fn at(t: &Timeline, layout: &Layout, frame: Frames) -> Animated {
        let mut out = Animated::default();
        if t.animations.is_empty() {
            return out;
        }
        let resolve = layout.resolver(t);
        // The dividing line first: single cell numbers then change what it made.
        let mut order: Vec<&Animation> = t.animations.iter().collect();
        order.sort_by_key(|a| a.property != Property::Divide);
        for animation in order {
            let keys = resolved(animation, &resolve);
            let Some(value) = value_at(&keys, frame) else {
                continue;
            };
            match animation.target {
                Target::Item(id) => {
                    let on: Option<&PlacedItem> = layout
                        .items
                        .iter()
                        .find(|p| p.id == id && p.from <= frame && frame < p.to);
                    let Some(placed) = on else { continue };
                    let item = out
                        .items
                        .entry(id)
                        .or_insert_with(|| t.items[placed.index].clone());
                    set_on_item(item, animation.property, value);
                }
                Target::Clip(id) => {
                    if layout.clip_at(frame).map(|c| c.id) != Some(id) {
                        continue;
                    }
                    let Some(clip) = t.clip(id) else { continue };
                    let clip = out.clips.entry(id).or_insert_with(|| clip.clone());
                    if let Property::Crop(side) = animation.property {
                        set_side(&mut clip.crop, side, value);
                    }
                }
            }
        }
        out
    }
}

fn set_side(crop: &mut Crop, side: Side, value: f32) {
    let v = value.clamp(0.0, 1.0 - Crop::LEAST - 0.001);
    match side {
        Side::Left => crop.left = v,
        Side::Top => crop.top = v,
        Side::Right => crop.right = v,
        Side::Bottom => crop.bottom = v,
    }
    // Never less than `Crop::LEAST` of the picture: the side that moved gives way.
    let room = 1.0 - Crop::LEAST;
    let (w, h) = (crop.left + crop.right, crop.top + crop.bottom);
    if w > room {
        let over = w - room;
        match side {
            Side::Left => crop.left -= over,
            _ => crop.right -= over,
        }
    }
    if h > room {
        let over = h - room;
        match side {
            Side::Top => crop.top -= over,
            _ => crop.bottom -= over,
        }
    }
}

/// The place of a thing that has one.
pub fn place_mut(what: &mut What) -> Option<&mut Place> {
    match what {
        What::Picture { place, .. }
        | What::Text { place, .. }
        | What::Character { place, .. }
        | What::Prop { place, .. }
        | What::Chat { place, .. } => Some(place),
        _ => None,
    }
}

fn set_on_item(item: &mut Item, property: Property, v: f32) {
    if let Property::Divide = property {
        if let What::Split {
            layout, cells, gap, ..
        } = &mut item.what
            && cells.len() == 2
        {
            let d = v.clamp(0.0, 1.0);
            let g = *gap * (d.min(1.0 - d) * 20.0).clamp(0.0, 1.0);
            let (near, far) = ((d - g / 2.0).max(0.0), (d + g / 2.0).min(1.0));
            let rest = (1.0 - d - g / 2.0).max(0.0);
            let (a, b) = if *layout == SplitLayout::TopBottom {
                (
                    Rect::new(0.0, 0.0, 1.0, near),
                    Rect::new(0.0, far, 1.0, rest),
                )
            } else {
                (
                    Rect::new(0.0, 0.0, near, 1.0),
                    Rect::new(far, 0.0, rest, 1.0),
                )
            };
            cells[0].box_ = a;
            cells[1].box_ = b;
        }
        return;
    }
    if let What::Split { cells, .. } = &mut item.what {
        match property {
            Property::CellX(n) => cells
                .get_mut(n as usize)
                .map(|c| c.box_.x = v.clamp(-2.0, 3.0)),
            Property::CellY(n) => cells
                .get_mut(n as usize)
                .map(|c| c.box_.y = v.clamp(-2.0, 3.0)),
            Property::CellWidth(n) => cells
                .get_mut(n as usize)
                .map(|c| c.box_.width = v.clamp(0.0, 3.0)),
            Property::CellHeight(n) => cells
                .get_mut(n as usize)
                .map(|c| c.box_.height = v.clamp(0.0, 3.0)),
            Property::CellRound(n) => cells
                .get_mut(n as usize)
                .map(|c| c.round = v.clamp(0.0, 0.5)),
            Property::CellCrop(n, side) => cells
                .get_mut(n as usize)
                .map(|c| set_side(&mut c.crop, side, v)),
            _ => None,
        };
        return;
    }
    if let Property::Crop(side) = property {
        if let What::Picture { crop, .. } = &mut item.what {
            set_side(crop, side, v);
        }
        return;
    }
    if let Some(place) = place_mut(&mut item.what) {
        match property {
            Property::PlaceX => place.x = v,
            Property::PlaceY => place.y = v,
            Property::Size => place.width = v.max(0.0),
            Property::Turn => place.turn = v,
            Property::Opacity => place.opacity = v.clamp(0.0, 1.0),
            _ => {}
        }
    }
}

/// Whether `property` can be animated on `target` of this timeline (the rule `apply` uses).
pub fn fits(t: &Timeline, target: Target, property: Property) -> bool {
    match target {
        Target::Clip(id) => t.clip(id).is_some() && matches!(property, Property::Crop(_)),
        Target::Item(id) => {
            let Some(item) = t.item(id) else { return false };
            let mut probe = item.what.clone();
            let has_place = place_mut(&mut probe).is_some();
            match (&item.what, property) {
                (What::Split { cells, .. }, Property::Divide) => cells.len() == 2,
                (
                    What::Split { cells, .. },
                    Property::CellX(n)
                    | Property::CellY(n)
                    | Property::CellWidth(n)
                    | Property::CellHeight(n)
                    | Property::CellRound(n)
                    | Property::CellCrop(n, _),
                ) => usize::from(n) < cells.len(),
                (What::Picture { .. }, Property::Crop(_)) => true,
                (
                    _,
                    Property::PlaceX
                    | Property::PlaceY
                    | Property::Size
                    | Property::Turn
                    | Property::Opacity,
                ) => has_place,
                _ => false,
            }
        }
    }
}
