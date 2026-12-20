//! The one list of edits. The window, Claude's scripts and the command line all use it, so anything
//! one of them can do, the others can too.

use serde::{Deserialize, Serialize};

use crate::animation::*;
use crate::creative::*;
use crate::library::Span;
use crate::project::*;
use crate::time::{Frames, Ticks};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Command {
    RenameProject {
        name: String,
    },

    // ---- Media. Claude may not add, move or remove files. ----
    /// The id in `media` is ignored; a new one is given.
    AddMedia {
        media: Media,
    },
    /// One of the sounds that come with the app, by name. Claude may do this: no path is involved.
    AddLibrarySound {
        name: String,
    },
    RenameMedia {
        media: MediaId,
        name: String,
    },
    /// The file was moved, or another one takes its place.
    RelinkMedia {
        media: MediaId,
        path: String,
        fingerprint: String,
        kind: MediaKind,
    },
    /// Refused while it is in use, unless its clips may go too.
    RemoveMedia {
        media: MediaId,
        with_clips: bool,
    },
    /// Change how a run of words is written. None goes back to what was heard.
    FixWords {
        media: MediaId,
        first: WordKey,
        last: WordKey,
        text: Option<String>,
    },
    /// The same fix everywhere it was heard, for names: "Vidal" is always "Vedal".
    FixEverywhere {
        media: MediaId,
        heard: String,
        text: String,
    },

    // ---- Timelines ----
    /// Without a shape, the first video decides.
    NewTimeline {
        name: String,
        shape: Option<Shape>,
    },
    CopyTimeline {
        timeline: TimelineId,
        name: String,
    },
    RenameTimeline {
        timeline: TimelineId,
        name: String,
    },
    /// Moves it to the bin.
    DeleteTimeline {
        timeline: TimelineId,
    },
    RestoreTimeline {
        timeline: TimelineId,
    },
    /// Only the person may do this.
    EmptyBin,
    /// Puts it in this place in the row of edits.
    MoveTimeline {
        timeline: TimelineId,
        to: usize,
    },
    ChangeTimeline {
        timeline: TimelineId,
        to: TimelineChange,
    },
    SetLane {
        timeline: TimelineId,
        lane: LaneKind,
        to: LaneSettings,
    },

    // ---- The main lane ----
    /// With a slice, the new clips belong to it. `Start` and `End` then mean the start and end of its
    /// clips; a slice without clips goes where its place in the list says, and `at` is not used.
    Insert {
        timeline: TimelineId,
        pieces: Vec<NewPiece>,
        at: InsertAt,
        #[serde(default)]
        slice: Option<SliceId>,
    },
    Split {
        clip: ClipId,
        at: Ticks,
    },
    /// Take stretches out of one clip. They stay in the project and can come back.
    Cut {
        clip: ClipId,
        spans: Vec<Span>,
        why: String,
    },
    /// Take whole clips out. Main closes up unless a gap is asked for. Deleting a gap closes it.
    Delete {
        clips: Vec<ClipId>,
        leave_gap: bool,
        why: String,
    },
    /// Take out everything on Main between two places on the timeline.
    CutStretch {
        timeline: TimelineId,
        from: Frames,
        to: Frames,
        leave_gap: bool,
        why: String,
    },
    /// Take out a stretch of time on EVERY lane and close up the gap, as one edit: footage is cut at the
    /// edges (the pieces stay, switched off, so they can come back), things only partly inside are
    /// shortened, things wholly inside go, later things and animation keys move earlier by the length
    /// of the stretch. Keys inside the stretch go. Files are never touched.
    DeleteRange {
        timeline: TimelineId,
        from: Frames,
        to: Frames,
        why: String,
    },
    BringBack {
        clips: Vec<ClipId>,
    },
    /// `to` is on the clip's own clock: file time for video, time since its start for stills and gaps.
    Trim {
        clip: ClipId,
        edge: Edge,
        to: Ticks,
    },
    /// None puts them first.
    Move {
        clips: Vec<ClipId>,
        after: Option<ClipId>,
    },
    Freeze {
        clip: ClipId,
        at: Ticks,
        length: Frames,
    },
    ChangeClips {
        clips: Vec<ClipId>,
        to: ClipChange,
    },
    EditCaption {
        clip: ClipId,
        edit: CaptionEdit,
    },
    /// Mutes the clip and puts its sound on the Music lane, still tied to it.
    DetachSound {
        clip: ClipId,
    },
    /// No clips means every clip. Only between sentences, and never down to nothing.
    ShortenPauses {
        timeline: TimelineId,
        clips: Vec<ClipId>,
        strength: Strength,
    },

    // ---- Slices. See SLICES.md: Claude may not change a `Good` one, except for the joins. ----
    /// Added at the end of the list. Ids in `slices` are ignored; new ones are given.
    AddSlices {
        timeline: TimelineId,
        slices: Vec<Slice>,
    },
    /// Dropping a slice switches its clips off like a cut; keeping it again brings them back.
    ChangeSlice {
        slice: SliceId,
        to: SliceChange,
    },
    /// Takes its clips along on Main. None puts it first.
    MoveSlice {
        slice: SliceId,
        after: Option<SliceId>,
    },

    // ---- Raw footage: the recording after the reel that nobody edited yet. See REEL.md. ----
    /// Puts footage after the raw footage already there. Only video and sound.
    AddRaw {
        timeline: TimelineId,
        part: RawPart,
    },
    /// The raw part being worked on now starts at `to`, on its file's clock: what came before is used
    /// up. `to` may also go back, to do a stretch again. The part being worked on is the first one
    /// not used up, or the last one when all are; with `media`, only parts of that file count.
    UseRaw {
        timeline: TimelineId,
        to: Ticks,
        #[serde(default)]
        media: Option<MediaId>,
    },
    /// Takes this stretch of the recording off the raw footage, so it is no longer waiting to be
    /// edited. A stretch in the middle splits its part in two. The file itself is never touched, and
    /// anything already in the reel stays. Refused when no raw footage of that file is inside it.
    RemoveRaw {
        timeline: TimelineId,
        media: MediaId,
        span: Span,
    },
    /// These clips leave the reel, and their footage goes after the raw footage. Refused while
    /// something is tied to one of them. The other way round is `add_to_reel`.
    MakeRaw {
        clips: Vec<ClipId>,
    },

    // ---- The other lanes ----
    /// The id in `item` is ignored; a new one is given.
    AddItem {
        timeline: TimelineId,
        item: Item,
    },
    ChangeItem {
        item: Item,
    },
    RemoveItems {
        items: Vec<ItemId>,
    },

    // ---- Creative: the story and the project's characters. See CREATIVE.md. ----
    /// Writes the plan of the video, or with None takes it away. One undo step.
    SetStory {
        timeline: TimelineId,
        story: Option<Story>,
    },
    /// The id in `figure` is ignored; a new one is given (`f1`, `f2`...).
    AddFigure {
        figure: Figure,
    },
    /// Changes the character everywhere it is used.
    ChangeFigure {
        figure: Figure,
    },
    /// Refused while it is used, unless the things that use it may go too.
    RemoveFigure {
        figure: FigureId,
        with_uses: bool,
    },

    // ---- Animation: numbers that change over time. See animation.rs. ----
    /// Starts animating one number of a clip or a thing. A target that has this property animated
    /// already gets these keys instead (and these braces).
    AddAnimation {
        timeline: TimelineId,
        target: Target,
        property: Property,
        keys: Vec<Keyframe>,
        #[serde(default)]
        braces: Vec<Brace>,
    },
    /// All the keys of an animation, in any order. None left removes the animation.
    SetKeyframes {
        animation: AnimationId,
        keys: Vec<Keyframe>,
    },
    /// Takes out keys by their place in the list. None left removes the animation.
    RemoveKeyframes {
        animation: AnimationId,
        which: Vec<usize>,
    },
    /// The things that strain and spring with each push.
    SetBraces {
        animation: AnimationId,
        braces: Vec<Brace>,
    },
    RemoveAnimation {
        animation: AnimationId,
    },

    /// Clips go in on Main at `at`; everything else keeps its distance to the first thing copied.
    Paste {
        timeline: TimelineId,
        at: Frames,
        what: Clipping,
    },
    /// Forget that the person set these by hand.
    LetClaudeChange {
        clips: Vec<ClipId>,
        items: Vec<ItemId>,
    },
}

/// Fields left as None stay as they are.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimelineChange {
    pub shape: Option<Shape>,
    pub fit: Option<Fit>,
    pub volume: Option<u16>,
    pub even_loudness: Option<bool>,
    pub captions: Option<CaptionStyle>,
}

/// Fields left as None stay as they are, so it works for several clips at once.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipChange {
    pub speed_percent: Option<u32>,
    pub volume: Option<u16>,
    pub muted: Option<bool>,
    pub fade_in: Option<Frames>,
    pub fade_out: Option<Frames>,
    pub sound_early: Option<Frames>,
    pub framing: Option<Framing>,
    pub fit: Option<Fit>,
    /// The part of the video used. `Some(Crop::default())` takes the crop away. Refused when a side
    /// is below 0, or less than `Crop::LEAST` of the picture is left.
    pub crop: Option<Crop>,
}

/// The reason written on clips that dropping a slice switched off. Keeping the slice again brings back
/// exactly those, and not what was cut for another reason before.
pub const DROPPED_WITH_SLICE: &str = "dropped with its slice";

/// Fields left as None stay as they are.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SliceChange {
    pub name: Option<String>,
    pub why: Option<String>,
    pub state: Option<SliceState>,
}

/// Footage to put on Main. For an image, a freeze frame or a gap, only the length of the span counts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NewPiece {
    pub source: Source,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum InsertAt {
    Start,
    End,
    After(ClipId),
    /// Between clips if that is a join; otherwise the clip there is split.
    Frame(Frames),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Edge {
    Start,
    End,
}

/// Gentle is the normal choice. See PRODUCT_DECISIONS.md, "cuts that feel natural".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Strength {
    #[default]
    Gentle,
    Medium,
    Strong,
}

/// What Copy picks up. Names are the old ones until it is pasted.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Clipping {
    pub clips: Vec<Clip>,
    pub items: Vec<CopiedItem>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CopiedItem {
    /// How long after the first copied thing it starts.
    pub after: Frames,
    pub length: Frames,
    pub item: Item,
}

/// "Add to reel": a stretch of raw footage goes on Main at `at`, and the raw footage then starts where
/// that stretch ends. Send both as one edit. With the whole part, this turns raw footage into a clip.
pub fn add_to_reel(
    timeline: TimelineId,
    media: MediaId,
    span: Span,
    at: InsertAt,
    slice: Option<SliceId>,
) -> Vec<Command> {
    vec![
        Command::Insert {
            timeline,
            pieces: vec![NewPiece {
                source: Source::Media(media),
                span,
            }],
            at,
            slice,
        },
        Command::UseRaw {
            timeline,
            to: span.to,
            media: Some(media),
        },
    ]
}
