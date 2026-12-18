//! What a project is. Everything here is saved to disk and can be undone.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::animation::Animation;
use crate::change::Author;
use crate::creative::*;
use crate::library::Span;
use crate::time::{Frames, Rate, Ticks};

// ---- Names. One counter per project hands them out, and a number is never used twice. ----

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct MediaId(pub u32); // shown to Claude as m3
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct TimelineId(pub u32); // t4
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct ClipId(pub u32); // c17
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct ItemId(pub u32); // i52
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct SliceId(pub u32); // s3

/// Names one spoken word by when it starts in the file, in hundredths of a second. Its place in the
/// list would not do: that changes whenever an earlier part of the file is heard later.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct WordKey(pub u32);

// ---- The project ----

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// Raised when the saved shape changes in a way old versions cannot read.
    pub format: u32,
    pub name: String,
    pub media: Vec<Arc<Media>>,
    /// Each one is a finished video: the long edit, or one of five short clips. On screen: "edits".
    pub timelines: Vec<Arc<Timeline>>,
    /// Deleted timelines, oldest first. Only the person can empty it.
    pub bin: Vec<Binned>,
    pub next_id: u32,
    /// The characters of the whole project, used again and again by name. Editing one changes every
    /// use. Projects from before characters have none.
    #[serde(default)]
    pub figures: Vec<Figure>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Binned {
    pub timeline: Arc<Timeline>,
    pub by: Author,
    /// Seconds since 1970. After 30 days it may go for good.
    pub time: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Media {
    pub id: MediaId,
    pub name: String,
    pub path: String,
    /// Size and a hash of the first and last megabyte, to recognise a file that was moved or changed.
    pub fingerprint: String,
    pub kind: MediaKind,
    /// Spelling fixes, in time order, never overlapping. They follow the footage everywhere.
    pub word_fixes: Vec<WordFix>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum MediaKind {
    /// Width and height are as shown, after any turn the phone stored in the file.
    Video {
        length: Ticks,
        rate: Rate,
        width: u32,
        height: u32,
        has_sound: bool,
    },
    Image {
        width: u32,
        height: u32,
    },
    /// An animated gif. It repeats for as long as it is shown.
    Loop {
        length: Ticks,
        width: u32,
        height: u32,
    },
    Sound {
        length: Ticks,
    },
}

/// The words from `first` to `last` are shown as `text`, sharing the same stretch of time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WordFix {
    pub first: WordKey,
    pub last: WordKey,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    pub id: TimelineId,
    pub name: String,
    pub rate: Rate,
    pub shape: Shape,
    /// False until someone picks a shape or the first video sets it.
    pub shape_chosen: bool,
    pub fit: Fit,
    /// Percent, 0 to 200, for everything.
    pub volume: u16,
    /// Bring quiet and loud clips closer together.
    pub even_loudness: bool,
    pub captions: CaptionStyle,
    /// The main video in playing order. Cut pieces stay here, switched off, so they can come back.
    pub main: Vec<Clip>,
    /// Everything on the other lanes, sorted by id.
    pub items: Vec<Item>,
    /// Only lanes that someone changed. Use `Timeline::lane`.
    pub lanes: BTreeMap<LaneKind, LaneSettings>,
    /// The named parts of this edit, in playing order. Projects from before slices have none.
    #[serde(default)]
    pub slices: Vec<Slice>,
    /// The recording nobody edited yet, in order. It lies on screen right after the reel, but is not
    /// part of `main`: the length, playing, checks and export are the reel alone. See REEL.md.
    #[serde(default)]
    pub raw: Vec<RawPart>,
    /// The plan of the video, written before cutting. Seen on the Story tab.
    #[serde(default)]
    pub story: Option<Story>,
    /// Numbers that change over time: a split's dividing line, a crop, a place. See `animation.rs`.
    #[serde(default)]
    pub animations: Vec<Animation>,
}

/// A stretch of a recording that is waiting to be edited. Claude and the person work through it from
/// its start; `Command::UseRaw` moves the start on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RawPart {
    pub media: MediaId,
    /// Empty once it is used up. It stays, so that its last stretch can be done again.
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    Wide,     // 16:9
    Tall,     // 9:16
    Square,   // 1:1
    Portrait, // 4:5
}

/// What happens when a video does not have the shape of the timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fit {
    /// Fills the frame; the sides are lost.
    Fill,
    /// The whole picture, with a blurred copy behind it. Nothing is lost.
    Whole,
}

/// The seven lanes, top to bottom. They are fixed: people never manage lanes, only things on them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LaneKind {
    Captions,
    Text,
    Overlay,
    Effects,
    Main,
    Music,
    SoundEffects,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LaneSettings {
    pub volume: u16,
    pub muted: bool,
    pub hidden: bool,
    pub locked: bool,
}

// ---- The main lane ----

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: ClipId,
    pub source: Source,
    /// Where it starts on its own clock: file time for video, zero for stills and gaps.
    pub start: Ticks,
    /// How long it lasts on the timeline. The end in the file is worked out, never stored.
    pub length: Frames,
    pub speed_percent: u32, // 25 to 400
    pub volume: u16,        // percent, 0 to 200
    pub muted: bool,
    /// Fades the sound and the picture.
    pub fade_in: Frames,
    pub fade_out: Frames,
    /// Its sound starts this much before its picture, over the end of the clip before. Hides a jump.
    pub sound_early: Frames,
    pub framing: Framing,
    /// None follows the timeline.
    pub fit: Option<Fit>,
    /// Set when this piece is cut out: it takes no time, but can be brought back.
    pub cut: Option<CutNote>,
    pub caption_edits: Vec<CaptionEdit>,
    /// What the person set by hand. Claude leaves these alone.
    pub by_hand: Vec<Part>,
    /// Footage the person brought back. Claude does not cut it again.
    pub kept: Vec<Span>,
    /// The slice it belongs to. Pieces made from it by split, cut or freeze keep it.
    #[serde(default)]
    pub slice: Option<SliceId>,
    /// The part of the video that is used, before fit and framing. Nothing cut by default. The shown
    /// part fills the frame (`Fit::Fill`) or is shown whole (`Fit::Whole`), never stretched.
    #[serde(default)]
    pub crop: Crop,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Source {
    Media(MediaId),
    /// A freeze frame: one moment of a video, held like a picture.
    Freeze {
        media: MediaId,
        at: Ticks,
    },
    /// Black and silent.
    Gap,
}

/// Which part of the picture shows. `x` and `y` (0 to 1) end up in the middle of the frame, as far
/// as the edges allow. Scale 1 is the normal size.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Framing {
    pub scale: f32,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CutNote {
    pub by: Author,
    pub why: String,
    /// A whole clip was removed, so bringing it back must not glue it to its neighbour.
    pub whole: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Part {
    Start,
    End,
    /// Where it sits among the others.
    Order,
    Sound,
    Look,
    Text,
}

/// Changes to captions in this one use of the footage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CaptionEdit {
    BreakBefore(WordKey),
    JoinBefore(WordKey),
    Hide { first: WordKey, last: WordKey },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaptionStyle {
    pub on: bool,
    pub look: CaptionLook,
    pub place: CaptionPlace,
    /// 100 is the normal size.
    pub size_percent: u16,
    /// Words shown at once, 1 to 7.
    pub words: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptionLook {
    Clean,
    Bold,
    HighlightWord,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptionPlace {
    Low,
    Middle,
    High,
}

// ---- Slices: the named parts of one edit. See SLICES.md. ----

/// One moment of the video, such as "the 80 nuggets order". Its clips sit together on Main and carry
/// its id; things on top belong to the slice of the clip they are tied to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slice {
    pub id: SliceId,
    pub name: String,
    /// One line, at most `Slice::LONGEST_WHY` characters: why it is worth watching.
    pub why: String,
    /// Where the moment is in the recording. None for a slice made from nothing.
    pub source: Option<(MediaId, Span)>,
    pub state: SliceState,
    /// What the person set by hand: `Part::Text` for the name and why, `Part::Order` for its place.
    pub by_hand: Vec<Part>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SliceState {
    /// Listed, not chosen.
    Idea,
    /// Chosen, not edited yet.
    Kept,
    /// Has clips, waiting for the person to watch it.
    Draft,
    /// The person approved it. Claude may not change it, except for the joins.
    Good,
    /// Stays in the list and can come back. Its clips are switched off.
    Dropped,
}

// ---- The other lanes ----

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: ItemId,
    pub lane: LaneKind,
    /// 0 is the first row; higher rows are in front. The layout moves an item up if its row is taken.
    pub row: u8,
    pub start: Anchor,
    pub end: End,
    pub what: What,
    pub by_hand: Vec<Part>,
    /// This thing belongs to cell N of that split: it is drawn clipped to the cell, and its place is
    /// counted inside the cell (0.5, 0.5 is the middle of the cell).
    #[serde(default)]
    pub inside: Option<(ItemId, u8)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Anchor {
    /// Tied to a moment inside one main clip, so it moves, hides and returns with it.
    Moment { clip: ClipId, at: Ticks },
    /// Tied to the timeline itself, such as background music from the first frame.
    Timeline(Frames),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum End {
    After(Frames),
    At(Anchor),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum What {
    /// An image, a gif or a second video.
    Picture {
        media: MediaId,
        from: Ticks,
        place: Place,
        /// The part shown. It fills the picture's box: the box takes the crop's own shape.
        crop: Crop,
        volume: u16,
        enter: Motion,
        leave: Motion,
        #[serde(default)]
        moves: Vec<Move>,
        #[serde(default)]
        path: Vec<Key>,
        #[serde(default)]
        face: Option<(Face, Expression)>,
    },
    Text {
        text: String,
        look: TextLook,
        place: Place,
        enter: Motion,
        leave: Motion,
    },
    Sound {
        media: MediaId,
        from: Ticks,
        volume: u16,
        fade_in: Frames,
        fade_out: Frames,
        /// How loud the talking is while this plays. 100 leaves it alone.
        talk_percent: u16,
        /// How loud this is while someone talks. 100 leaves it alone.
        under_talk_percent: u16,
    },
    /// Grows to `amount` around a point in the frame, holds, and goes back. Long `arrive`: a push in.
    /// Zero: a snap.
    Zoom {
        amount: f32,
        x: f32,
        y: f32,
        arrive: Frames,
        leave: Frames,
        ease: Ease,
    },
    Flash {
        strength: f32,
    },
    Shake {
        strength: f32,
    },
    /// Goes to black and back, while sound and words go on.
    Black {
        arrive: Frames,
        leave: Frames,
    },
    /// Black and white.
    Grey,
    /// Blurs a box of the main picture, for words already on the video. `height` is a part of the frame.
    Cover {
        place: Place,
        height: f32,
    },
    /// Splits the main picture into cells (Effects lane). While it lasts the main picture is drawn
    /// into the cells that ask for it, not full frame.
    Split {
        layout: SplitLayout,
        cells: Vec<Cell>,
        /// Between cells, as a part of the frame's width.
        gap: f32,
        /// Behind the cells.
        background: String,
        enter: SplitMove,
        leave: SplitMove,
        length_in: Frames,
        length_out: Frames,
    },
    /// A little animated character (Overlay lane). `place.width` is its size.
    Character {
        figure: FigureId,
        place: Place,
        flip: bool,
        face: Expression,
        /// From each moment on, this face.
        faces: Vec<(Anchor, Expression)>,
        moves: Vec<Move>,
        path: Vec<Key>,
        say: Option<Bubble>,
        enter: Motion,
        leave: Motion,
    },
    /// A small drawing such as a sweat drop (Overlay lane).
    Prop {
        kind: PropKind,
        place: Place,
        moves: Vec<Move>,
        enter: Motion,
        leave: Motion,
    },
    /// Chat lines popping up (Text lane): the ones written here, and those of the recording's own
    /// chat from `log`. `place` is the middle of the column and its width.
    Chat {
        lines: Vec<ChatLine>,
        #[serde(default)]
        log: Option<ChatFrom>,
        style: ChatStyle,
        place: Place,
        /// Height of a line of words, as a part of the frame's height.
        size: f32,
        /// How long between lines that have no `after` of their own.
        every: Frames,
    },
}

/// Parts of the frame, not pixels, so it survives a change of shape. `x` and `y` are the centre.
/// The height follows from the picture. `turn` is in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub turn: f32,
    pub opacity: f32,
}

/// How much is hidden at each side, 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Crop {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    pub kind: MotionKind,
    pub length: Frames,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MotionKind {
    None,
    Fade,
    Pop,
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,
    Shake,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ease {
    Straight,
    Soft,
    Overshoot,
}

/// Colours are written "#rrggbb".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextLook {
    pub font: String,
    pub bold: bool,
    /// Height of a line as a part of the frame's height.
    pub size: f32,
    pub colour: String,
    pub outline: Option<String>,
    pub background: Option<String>,
}

// ---- Starting values ----

impl Default for LaneSettings {
    fn default() -> Self {
        LaneSettings {
            volume: 100,
            muted: false,
            hidden: false,
            locked: false,
        }
    }
}

impl Default for Framing {
    fn default() -> Self {
        Framing {
            scale: 1.0,
            x: 0.5,
            y: 0.5,
        }
    }
}

impl Default for Place {
    fn default() -> Self {
        Place {
            x: 0.5,
            y: 0.5,
            width: 0.5,
            turn: 0.0,
            opacity: 1.0,
        }
    }
}

impl Default for Motion {
    fn default() -> Self {
        Motion {
            kind: MotionKind::None,
            length: Frames(8),
        }
    }
}

impl Default for CaptionStyle {
    fn default() -> Self {
        CaptionStyle {
            on: true,
            look: CaptionLook::Clean,
            place: CaptionPlace::Low,
            size_percent: 100,
            words: 5,
        }
    }
}

impl Default for TextLook {
    fn default() -> Self {
        TextLook {
            font: "Segoe UI".into(),
            bold: true,
            size: 0.09,
            colour: "#ffffff".into(),
            outline: Some("#000000".into()),
            background: None,
        }
    }
}

// ---- Small questions about these types ----

impl Project {
    pub fn new(name: &str) -> Project {
        let first = Timeline::new(TimelineId(1), "Edit 1");
        Project {
            format: 1,
            name: name.into(),
            media: Vec::new(),
            timelines: vec![Arc::new(first)],
            bin: Vec::new(),
            next_id: 2,
            figures: Vec::new(),
        }
    }

    pub fn media(&self, id: MediaId) -> Option<&Media> {
        self.media.iter().find(|m| m.id == id).map(|m| m.as_ref())
    }

    pub fn timeline(&self, id: TimelineId) -> Option<&Arc<Timeline>> {
        self.timelines.iter().find(|t| t.id == id)
    }

    pub fn timeline_with_clip(&self, id: ClipId) -> Option<&Arc<Timeline>> {
        self.timelines.iter().find(|t| t.clip(id).is_some())
    }

    pub fn timeline_with_item(&self, id: ItemId) -> Option<&Arc<Timeline>> {
        self.timelines.iter().find(|t| t.item(id).is_some())
    }

    pub fn timeline_with_slice(&self, id: SliceId) -> Option<&Arc<Timeline>> {
        self.timelines.iter().find(|t| t.slice(id).is_some())
    }
}

impl Timeline {
    pub fn new(id: TimelineId, name: &str) -> Timeline {
        Timeline {
            id,
            name: name.into(),
            rate: Rate::THIRTY,
            shape: Shape::Wide,
            shape_chosen: false,
            fit: Fit::Fill,
            volume: 100,
            even_loudness: true,
            captions: CaptionStyle::default(),
            main: Vec::new(),
            items: Vec::new(),
            lanes: BTreeMap::new(),
            slices: Vec::new(),
            raw: Vec::new(),
            story: None,
            animations: Vec::new(),
        }
    }

    /// How much raw footage is left, for "Raw 2:01:09 left".
    pub fn raw_left(&self) -> Ticks {
        Ticks(self.raw.iter().map(|p| p.span.length().0).sum())
    }

    /// Whether this file should go in as raw footage instead of a clip: a long recording put on an
    /// edit that has nothing on it yet. Shorter things, and anything on a started edit, become clips.
    pub fn takes_as_raw(&self, kind: &MediaKind) -> bool {
        let recording = matches!(kind, MediaKind::Video { .. } | MediaKind::Sound { .. });
        recording
            && self.main.is_empty()
            && self.raw.is_empty()
            && kind.length().is_some_and(|l| l >= RawPart::LONG)
    }

    pub fn clip(&self, id: ClipId) -> Option<&Clip> {
        self.main.iter().find(|c| c.id == id)
    }

    pub fn item(&self, id: ItemId) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn lane(&self, kind: LaneKind) -> LaneSettings {
        self.lanes.get(&kind).copied().unwrap_or_default()
    }

    pub fn slice(&self, id: SliceId) -> Option<&Slice> {
        self.slices.iter().find(|s| s.id == id)
    }
}

impl RawPart {
    /// A recording at least this long, put on an empty edit, goes in as raw footage.
    pub const LONG: Ticks = Ticks(600 * crate::time::TICKS_PER_SECOND);

    pub fn is_used_up(&self) -> bool {
        self.span.length() <= Ticks::ZERO
    }
}

impl Slice {
    pub const LONGEST_WHY: usize = 200;
}

impl Clip {
    pub fn new(id: ClipId, source: Source, start: Ticks, length: Frames) -> Clip {
        Clip {
            id,
            source,
            start,
            length,
            speed_percent: 100,
            volume: 100,
            muted: false,
            fade_in: Frames::ZERO,
            fade_out: Frames::ZERO,
            sound_early: Frames::ZERO,
            framing: Framing::default(),
            fit: None,
            cut: None,
            caption_edits: Vec::new(),
            by_hand: Vec::new(),
            kept: Vec::new(),
            slice: None,
            crop: Crop::default(),
        }
    }

    pub fn is_live(&self) -> bool {
        self.cut.is_none()
    }

    /// The file it shows, also for a freeze frame.
    pub fn media(&self) -> Option<MediaId> {
        match self.source {
            Source::Media(media) | Source::Freeze { media, .. } => Some(media),
            Source::Gap => None,
        }
    }

    /// The moment in the file shown `offset` frames after the clip starts.
    pub fn footage_at(&self, offset: Frames, rate: Rate) -> Ticks {
        self.start + rate.footage(offset, self.speed_percent)
    }

    /// Where the clip ends in the file.
    pub fn end(&self, rate: Rate) -> Ticks {
        self.footage_at(self.length, rate)
    }

    /// How many frames after the clip starts this moment of the file shows. Can be outside the clip.
    pub fn offset_of(&self, at: Ticks, rate: Rate) -> Frames {
        rate.frames(at - self.start, self.speed_percent)
    }
}

impl Shape {
    /// Width divided by height.
    pub fn ratio(self) -> f32 {
        match self {
            Shape::Wide => 16.0 / 9.0,
            Shape::Tall => 9.0 / 16.0,
            Shape::Square => 1.0,
            Shape::Portrait => 4.0 / 5.0,
        }
    }

    pub fn closest_to(width: u32, height: u32) -> Shape {
        let ratio = width as f32 / height.max(1) as f32;
        let far = |s: &Shape| (s.ratio() / ratio).ln().abs();
        let all = [Shape::Wide, Shape::Tall, Shape::Square, Shape::Portrait];
        all.into_iter()
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .unwrap_or(Shape::Wide)
    }
}

impl MediaKind {
    /// None for a still image, which has no length of its own.
    pub fn length(&self) -> Option<Ticks> {
        match self {
            MediaKind::Video { length, .. }
            | MediaKind::Loop { length, .. }
            | MediaKind::Sound { length } => Some(*length),
            MediaKind::Image { .. } => None,
        }
    }

    /// Width and height. None for sound.
    pub fn size(&self) -> Option<(u32, u32)> {
        match self {
            MediaKind::Video { width, height, .. }
            | MediaKind::Image { width, height }
            | MediaKind::Loop { width, height, .. } => Some((*width, *height)),
            MediaKind::Sound { .. } => None,
        }
    }

    pub fn has_sound(&self) -> bool {
        matches!(
            self,
            MediaKind::Sound { .. }
                | MediaKind::Video {
                    has_sound: true,
                    ..
                }
        )
    }
}

impl What {
    /// Whether this kind of thing may sit on a lane.
    pub fn fits(&self, lane: LaneKind) -> bool {
        match self {
            What::Picture { .. } | What::Character { .. } | What::Prop { .. } => {
                lane == LaneKind::Overlay
            }
            What::Text { .. } | What::Chat { .. } => lane == LaneKind::Text,
            What::Sound { .. } => matches!(lane, LaneKind::Music | LaneKind::SoundEffects),
            What::Zoom { .. }
            | What::Flash { .. }
            | What::Shake { .. }
            | What::Black { .. }
            | What::Grey
            | What::Cover { .. }
            | What::Split { .. } => lane == LaneKind::Effects,
        }
    }

    pub fn media(&self) -> Option<MediaId> {
        match self {
            What::Picture { media, .. } | What::Sound { media, .. } => Some(*media),
            _ => None,
        }
    }
}
