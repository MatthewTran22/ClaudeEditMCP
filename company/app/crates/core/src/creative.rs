//! The types of the creative plan (company/CREATIVE.md): crop and split screen, little characters,
//! chat, and the story. Plain data, saved with the project. Every field added to an old type has a
//! serde default, so projects saved before this file still open.
//!
//! Names that differ from the plan, because the old ones were taken: the plan's `Part` is
//! `FigurePart` (`Part` already says what a person set by hand) and its `Shape` is `FigureShape`
//! (`Shape` is the timeline's Wide/Tall/Square).

use serde::{Deserialize, Serialize};

use crate::project::*;
use crate::time::{Frames, Ticks};

// ---- Parts of the frame ----

/// A box in the frame, as parts of it: `x` and `y` are the top left, so 0, 0, 1, 1 is the whole frame.
/// (A `Layer` uses its middle instead.)
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const FULL: Rect = Rect {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
    };

    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn centre(&self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    /// Straight line from `a` (p = 0) to `b` (p = 1). Both ends are exact.
    pub fn lerp(a: Rect, b: Rect, p: f32) -> Rect {
        let mix = |u: f32, v: f32| if p >= 1.0 { v } else { u + (v - u) * p };
        Rect {
            x: mix(a.x, b.x),
            y: mix(a.y, b.y),
            width: mix(a.width, b.width),
            height: mix(a.height, b.height),
        }
    }

    /// Whether it lies inside the frame and has a size.
    pub fn is_in_frame(&self) -> bool {
        let eps = 1e-4;
        self.width > eps
            && self.height > eps
            && self.x >= -eps
            && self.y >= -eps
            && self.right() <= 1.0 + eps
            && self.bottom() <= 1.0 + eps
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.right() && y >= self.y && y <= self.bottom()
    }
}

impl Crop {
    /// The smallest part of the picture a crop may leave, so a picture never shrinks to a line.
    pub const LEAST: f32 = 0.02;

    pub fn is_none(&self) -> bool {
        *self == Crop::default()
    }

    /// How much of the width and height is left.
    pub fn kept(&self) -> (f32, f32) {
        (1.0 - self.left - self.right, 1.0 - self.top - self.bottom)
    }

    /// Each side 0 or more, and at least `LEAST` of each direction left. NaN is refused.
    pub fn is_valid(&self) -> bool {
        let (w, h) = self.kept();
        [self.left, self.top, self.right, self.bottom]
            .iter()
            .all(|v| (0.0..1.0).contains(v))
            && w >= Self::LEAST
            && h >= Self::LEAST
    }

    /// The shown part as a box of the source.
    pub fn shown(&self) -> Rect {
        let (w, h) = self.kept();
        Rect::new(self.left, self.top, w, h)
    }

    /// Width divided by height of the shown part, when the whole source is `width` by `height`.
    pub fn aspect(&self, width: u32, height: u32) -> f32 {
        let (w, h) = self.kept();
        (width as f32 * w) / (height.max(1) as f32 * h.max(1e-6))
    }

    /// `inner` is a crop of what `self` shows: the result is the same part, counted on the source.
    pub fn then(&self, inner: &Crop) -> Crop {
        let (w, h) = self.kept();
        Crop {
            left: self.left + inner.left * w,
            top: self.top + inner.top * h,
            right: self.right + inner.right * w,
            bottom: self.bottom + inner.bottom * h,
        }
    }

    pub fn lerp(a: &Crop, b: &Crop, p: f32) -> Crop {
        let mix = |u: f32, v: f32| if p >= 1.0 { v } else { u + (v - u) * p };
        Crop {
            left: mix(a.left, b.left),
            top: mix(a.top, b.top),
            right: mix(a.right, b.right),
            bottom: mix(a.bottom, b.bottom),
        }
    }
}

// ---- Split screen ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// A layout only gives the starting boxes (`SplitLayout::boxes`). After a cell is moved by hand the
/// split is `Free`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplitLayout {
    LeftRight,
    TopBottom,
    PictureInPicture { corner: Corner },
    Thirds,
    Free,
}

/// What a cell shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CellSource {
    /// Whatever main clip plays at that frame, so a split runs across cuts.
    Main,
    /// Another video or picture, on its own clock from the split's start.
    Media { media: MediaId, from: Ticks },
    /// An empty panel, for a character or chat to stand on.
    Colour(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    /// Where the cell is, as parts of the frame. (`box` is a keyword: the saved name is `box_`.)
    pub box_: Rect,
    pub source: CellSource,
    /// The part of the source shown. For `Main` it is counted on what the main clip shows after its
    /// own crop. The shown part fills the box.
    #[serde(default)]
    pub crop: Crop,
    pub fit: Fit,
    /// Rounded corners, as a part of the frame's height.
    #[serde(default)]
    pub round: f32,
}

impl Cell {
    pub fn new(box_: Rect, source: CellSource) -> Cell {
        Cell {
            box_,
            source,
            crop: Crop::default(),
            fit: Fit::Fill,
            round: 0.0,
        }
    }
}

/// How a split comes and goes. `Cut` ignores the length.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplitMove {
    Cut,
    /// The main picture squeezes between full frame and its cell while the other cells slide in from
    /// the nearest edge.
    Slide,
    /// The cells fade in over the full-frame picture.
    Fade,
    /// Every cell that is not the whole frame grows from its corner.
    Grow,
}

impl SplitLayout {
    /// The starting boxes, with `gap` (a part of the frame's width) between them. Not for `Free`,
    /// which starts as two halves.
    pub fn boxes(self, gap: f32) -> Vec<Rect> {
        let gap = gap.clamp(0.0, 0.5);
        match self {
            SplitLayout::LeftRight | SplitLayout::Free => {
                let w = (1.0 - gap) / 2.0;
                vec![Rect::new(0.0, 0.0, w, 1.0), Rect::new(w + gap, 0.0, w, 1.0)]
            }
            SplitLayout::TopBottom => {
                let h = (1.0 - gap) / 2.0;
                vec![Rect::new(0.0, 0.0, 1.0, h), Rect::new(0.0, h + gap, 1.0, h)]
            }
            SplitLayout::Thirds => {
                let w = (1.0 - 2.0 * gap) / 3.0;
                (0..3)
                    .map(|i| Rect::new(i as f32 * (w + gap), 0.0, w, 1.0))
                    .collect()
            }
            SplitLayout::PictureInPicture { corner } => {
                // Same fractions of width and height, so the small box has the frame's own shape.
                let (size, margin) = (0.3, 0.03);
                let far = 1.0 - size - margin;
                let (x, y) = match corner {
                    Corner::TopLeft => (margin, margin),
                    Corner::TopRight => (far, margin),
                    Corner::BottomLeft => (margin, far),
                    Corner::BottomRight => (far, far),
                };
                vec![Rect::FULL, Rect::new(x, y, size, size)]
            }
        }
    }

    /// The cells a layout starts with: the main video in the first, a dark panel in the others.
    pub fn starting_cells(self, gap: f32) -> Vec<Cell> {
        self.boxes(gap)
            .into_iter()
            .enumerate()
            .map(|(i, b)| {
                let source = if i == 0 {
                    CellSource::Main
                } else {
                    CellSource::Colour("#1d1b2e".into())
                };
                Cell::new(b, source)
            })
            .collect()
    }
}

// ---- Characters ----

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct FigureId(pub u32); // shown to Claude as f1

/// A character the project draws itself, used again and again by name. Editing it changes every use.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Figure {
    pub id: FigureId,
    pub name: String,
    pub parts: Vec<FigurePart>,
    pub face: Option<Face>,
    /// A picture from the media list used as the body: a pasted logo, a photo. Parts and face are
    /// drawn on top of it if given.
    pub picture: Option<MediaId>,
    /// The colour of the thick line round the parts, when they have none of their own.
    pub outline: Option<String>,
}

/// One flat shape of a character. Coordinates are in the character's own square, -1 to 1, y down.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FigurePart {
    pub shape: FigureShape,
    pub fill: Option<String>,
    pub line: Option<String>,
    pub width: f32,
    pub tag: PartTag,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FigureShape {
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        round: f32,
    },
    Ellipse {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
    Poly(Vec<(f32, f32)>),
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    },
}

/// Moves use the tags: a waddle swings the legs, a bob moves the head, a wave lifts an arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PartTag {
    Body,
    Head,
    ArmLeft,
    ArmRight,
    LegLeft,
    LegRight,
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Face {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub eyes: Eyes,
    pub colour: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Eyes {
    Dots,
    Round,
    Square,
    Visor,
}

/// The mouth, brows and eyes follow from the expression. `Dead` has x eyes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Expression {
    #[default]
    Calm,
    Happy,
    Laugh,
    Scared,
    Angry,
    Sad,
    Shocked,
    Dead,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MoveKind {
    /// Fast small jitter: stress.
    Shake,
    /// Up and down: talking or idle.
    Bob,
    /// Side tilt and swinging legs: walking.
    Waddle,
    /// Hops, squashing on landing.
    Bounce,
    Spin,
    /// Drops from the head that fall and fade.
    Sweat,
    Tears,
    /// Puffs from the head: angry.
    Steam,
    /// A quick recoil away from a side (`Move::angle`), settling back; `from` is when, `until` (or 12
    /// frames later) the end. One move for each time it happens.
    Flinch,
    /// Pushed against by something that gives way: strains (squeezes a little toward the side away
    /// from the push) over the first 70% of `from` to `until`, then springs back with a small recoil.
    /// Made by `Animation::braces`; `angle` is the way it is pushed.
    Brace,
}

/// A move runs from `from` until `until`, or to the end of the thing it is on. Anchors, so a move
/// follows its clip.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Move {
    pub kind: MoveKind,
    pub from: Anchor,
    pub until: Option<Anchor>,
    /// 1 is the normal strength. 0 to 3.
    pub strength: f32,
    /// 1 is the normal speed (see `pose.rs` for each move's period). 0.25 to 4.
    #[serde(default = "one")]
    pub speed: f32,
    /// For a flinch: the way the thing is knocked, in degrees: 0 right, 90 down, 180 left, 270 up.
    #[serde(default)]
    pub angle: f32,
}

fn one() -> f32 {
    1.0
}

/// Where a thing is at one moment of its time on screen. Between two keys it eases (`Ease::Soft`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Key {
    /// Frames after the thing starts.
    pub at: Frames,
    pub x: f32,
    pub y: f32,
    /// As `Place::width`.
    pub size: f32,
    /// Degrees.
    pub turn: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BubbleKind {
    Talk,
    Think,
    Shout,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bubble {
    pub text: String,
    pub from: Anchor,
    pub length: Frames,
    pub kind: BubbleKind,
}

/// Emoji-like drawings of our own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PropKind {
    Sweat,
    Tear,
    Exclaim,
    Question,
    /// The cross vein.
    Anger,
    Heart,
    Star,
    Skull,
    Fire,
    Zzz,
}

/// What a character (or prop) looks like at one frame, worked out in `layers_at` from the frame and
/// the item's id alone: no clock, no random numbers. `crates/draw` draws it. All lengths are in the
/// character's own units (-1 to 1 across, y down); turns are in degrees, clockwise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub expression: Expression,
    pub flip: bool,
    /// The whole body, round its middle.
    pub turn: f32,
    /// Squash and stretch of the whole body, 1 is normal.
    pub stretch_x: f32,
    pub stretch_y: f32,
    pub body: PartPose,
    pub head: PartPose,
    pub arm_left: PartPose,
    pub arm_right: PartPose,
    pub leg_left: PartPose,
    pub leg_right: PartPose,
    pub other: PartPose,
    /// At most `Pose::MOST_DROPS`.
    pub drops: Vec<Droplet>,
}

impl Pose {
    pub const MOST_DROPS: usize = 12;

    pub fn part(&self, tag: PartTag) -> PartPose {
        match tag {
            PartTag::Body => self.body,
            PartTag::Head => self.head,
            PartTag::ArmLeft => self.arm_left,
            PartTag::ArmRight => self.arm_right,
            PartTag::LegLeft => self.leg_left,
            PartTag::LegRight => self.leg_right,
            PartTag::Other => self.other,
        }
    }

    pub fn resting(expression: Expression, flip: bool) -> Pose {
        Pose {
            expression,
            flip,
            ..Pose::default()
        }
    }
}

impl Default for Pose {
    fn default() -> Self {
        Pose {
            expression: Expression::Calm,
            flip: false,
            turn: 0.0,
            stretch_x: 1.0,
            stretch_y: 1.0,
            body: PartPose::default(),
            head: PartPose::default(),
            arm_left: PartPose::default(),
            arm_right: PartPose::default(),
            leg_left: PartPose::default(),
            leg_right: PartPose::default(),
            other: PartPose::default(),
            drops: Vec::new(),
        }
    }
}

/// How far one tagged part is moved from where the figure has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PartPose {
    /// Round the part's own middle.
    pub turn: f32,
    pub dx: f32,
    pub dy: f32,
}

/// One sweat drop, tear or puff.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Droplet {
    pub kind: MoveKind,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub opacity: f32,
}

// ---- Chat ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatStyle {
    /// A column like a stream chat: new lines come in at the bottom and push the others up.
    Rise,
    /// Each line pops up at its own place in the box, stays a moment, pops away.
    Pop,
    /// Many lines quickly, rising fast: for a big moment.
    Burst,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChatLine {
    /// "auto" takes a made-up name from our own list.
    pub name: String,
    /// "#rrggbb". None: one of 12 colours by a hash of the name, so a name keeps its colour.
    pub colour: Option<String>,
    pub text: String,
    /// How long after the line before it. None: the chat's `every`.
    pub after: Option<Frames>,
}

// ---- Story ----

/// The plan of a long video, written where the person can see it. Times are on the recording.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Story {
    pub premise: String,
    pub goal: String,
    pub ending: String,
    /// How long the video should be. Zero: not said.
    pub length_goal: Frames,
    pub acts: Vec<Act>,
    /// Running jokes and callbacks.
    pub threads: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Act {
    pub name: String,
    /// Where it starts in the recording.
    pub from: (MediaId, Ticks),
    /// Where it ends in the same file.
    pub to: Ticks,
    /// What changes in this act.
    pub change: String,
    pub beats: Vec<Beat>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Beat {
    pub at: Ticks,
    pub what: String,
    pub kind: BeatKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BeatKind {
    Setup,
    Turn,
    Payoff,
    Breather,
}

impl Story {
    pub const MOST_ACTS: usize = 12;
    pub const MOST_BEATS: usize = 60;
    pub const MOST_THREADS: usize = 20;
    /// A line of the story, in characters.
    pub const LONGEST: usize = 400;
}

// ---- The real chat of a stream ----

/// One message of a stream's chat, at its moment of the recording.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub at: Ticks,
    pub name: String,
    /// "#rrggbb", if the chat said which.
    pub colour: Option<String>,
    /// Emotes are kept as their text for now.
    pub text: String,
}

/// The chat of one recording, in time order. It can hold 100,000 messages, so it is never part of the
/// project or of an undo step: it lies beside the words (`Library::chat`, one file per media).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ChatLog {
    pub messages: Vec<ChatMessage>,
}

impl ChatLog {
    /// Sorts by time (stable), so `upto` and `between` can search.
    pub fn new(mut messages: Vec<ChatMessage>) -> ChatLog {
        messages.sort_by_key(|m| m.at);
        ChatLog { messages }
    }

    /// How many messages are at or before `at`.
    pub fn upto(&self, at: Ticks) -> usize {
        self.messages.partition_point(|m| m.at <= at)
    }

    /// The places (in `messages`) of those from `from` up to, not including, `to`.
    pub fn between(&self, from: Ticks, to: Ticks) -> std::ops::Range<usize> {
        let a = self.messages.partition_point(|m| m.at < from);
        let b = self.messages.partition_point(|m| m.at < to).max(a);
        a..b
    }
}

/// Where a chat takes its lines from: this stretch of the recording's own chat. The lines follow
/// the footage, so a cut that skips a stretch skips its chat.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChatFrom {
    pub media: MediaId,
    pub from: Ticks,
    pub to: Ticks,
}
