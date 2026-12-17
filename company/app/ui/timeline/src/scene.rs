//! What is on the lanes, as plain data in places of the strip (see `editor_core::strip`), and what lies
//! under a point. No drawing here, so both are tested without a browser.

use std::collections::{BTreeMap, HashMap};

use editor_core::captions::Caption;
use editor_core::{
    ClipId, Edge, Frames, Item, ItemId, LaneKind, Layout, MediaId, Project, SliceId, SliceState,
    Source, Spot, Strip, Ticks, Timeline, What, WordKey,
};
use editor_ui_kit::times::clock;
use editor_ui_state::{Marks, View};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Video,
    Image,
    Text,
    Caption,
    Sound,
    Effect,
    Gap,
    /// The raw footage after the reel.
    Raw,
    /// A stretch in the thin line above Main.
    Stretch,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Clip(ClipId),
    Item(ItemId),
    /// A caption: its clip and its first and last word, as `CaptionEdit::Hide` wants them.
    Caption(ClipId, WordKey, WordKey),
    Raw(usize),
    Stretch(SliceId),
}

/// One thing on a lane, from place `from` to place `to`.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub from: f64,
    pub to: f64,
    /// 0 is the bottom row of its lane.
    pub row: u8,
    pub kind: Kind,
    pub target: Target,
    pub label: String,
    /// The file its pictures and wave come from.
    pub media: Option<MediaId>,
    /// The moment of the file at its left edge, and how fast it runs.
    pub start: Ticks,
    pub speed_percent: u32,
    /// Claude added or changed it.
    pub claude: bool,
    /// A stretch the person approved.
    pub good: bool,
}

/// A place where footage was cut out. Several close together are one mark.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub at: f64,
    pub pieces: Vec<ClipId>,
    pub length: Frames,
    pub claude: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    /// The reel's live clips, then the raw footage, in order.
    pub main: Vec<Block>,
    pub cuts: Vec<Cut>,
    pub lanes: BTreeMap<LaneKind, Vec<Block>>,
    /// Rows a lane needs, 1 to `MOST_ROWS`.
    pub rows: BTreeMap<LaneKind, u8>,
    pub stretches: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Clip(ClipId),
    /// The start or end of a clip of Main, for trimming.
    Edge(ClipId, Edge),
    Item(ItemId),
    Caption(ClipId, WordKey, WordKey),
    Cut(Vec<ClipId>),
    Raw {
        index: usize,
        at: Ticks,
    },
    Stretch(SliceId),
    Empty,
}

/// A row of the lanes area that takes the mouse: a lane, or the thin line of stretches above Main.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Lane(LaneKind),
    Stretches,
}

/// How far from a caption a click still chooses it, in pixels.
pub const CAPTION_REACH: f64 = 3.0;
/// Captions narrower than this many pixels on average are drawn as one band.
pub const QUIET_BAND: f64 = 48.0;
/// How far from an edge of a clip a trim can be grabbed.
pub const EDGE: f64 = 8.0;
/// How far from a cut mark a click still counts.
pub const CUT_REACH: f64 = 6.0;

pub fn build(
    project: &Project,
    t: &Timeline,
    layout: &Layout,
    strip: &Strip,
    marks: &Marks,
    captions: &[Caption],
) -> Scene {
    let mut scene = Scene::default();
    let name_of = |media: MediaId| {
        project
            .media(media)
            .map_or("Missing file".to_string(), |m| m.name.clone())
    };

    // The first words said in each clip, as in the mock. Captions come in playing order.
    let mut first_words: HashMap<ClipId, String> = HashMap::new();
    for caption in captions {
        first_words.entry(caption.clip).or_insert_with(|| {
            let words: Vec<&str> = caption.words.iter().map(|w| w.text.as_str()).collect();
            words.join(" ")
        });
    }
    let mut shown = None;
    for placed in &layout.clips {
        let clip = &t.main[placed.index];
        let media = clip.media();
        // The file's name shows on the first clip and again when the source changes; the others show
        // what is said first in them, or how long they last when nothing is said.
        let label = match media {
            _ if matches!(clip.source, Source::Gap) => {
                format!("Gap {:.1}s", clip.length.seconds(t.rate))
            }
            Some(m) if shown != Some(m) => name_of(m),
            _ => first_words
                .remove(&clip.id)
                .unwrap_or_else(|| clock(clip.length, t.rate)),
        };
        shown = media.or(shown);
        scene.main.push(Block {
            from: placed.from.0 as f64,
            to: placed.to.0 as f64,
            row: 0,
            kind: match clip.source {
                Source::Gap => Kind::Gap,
                Source::Freeze { .. } => Kind::Image,
                Source::Media(_) => Kind::Video,
            },
            target: Target::Clip(clip.id),
            label,
            media,
            start: clip.start,
            speed_percent: clip.speed_percent,
            claude: marks.clips.contains(&clip.id),
            good: false,
        });
    }
    for join in &layout.joins {
        scene.cuts.push(Cut {
            at: join.at.0 as f64,
            pieces: join.pieces.clone(),
            length: join.length,
            claude: join.pieces.iter().any(|id| marks.clips.contains(id)),
        });
    }
    for part in &strip.raw {
        let label = format!(
            "Not edited yet, {} to {}",
            super::ruler::clock_seconds(part.span.from.seconds()),
            super::ruler::clock_seconds(part.span.to.seconds())
        );
        scene.main.push(Block {
            from: part.from,
            to: part.to,
            row: 0,
            kind: Kind::Raw,
            target: Target::Raw(part.index),
            label,
            media: Some(part.media),
            start: part.span.from,
            // One frame of place is `squeeze` frames of the recording.
            speed_percent: (100.0 * strip.squeeze).round() as u32,
            claude: false,
            good: false,
        });
    }

    for placed in &layout.items {
        let item = &t.items[placed.index];
        let lane = item.lane;
        let rows = scene.rows.entry(lane).or_insert(1);
        *rows = (*rows)
            .max(placed.row + 1)
            .min(editor_core::layout::MOST_ROWS);
        scene.lanes.entry(lane).or_default().push(item_block(
            project,
            item,
            placed.from,
            placed.to,
            placed.row,
            marks.items.contains(&item.id),
        ));
    }
    for caption in captions {
        let text: Vec<&str> = caption.words.iter().map(|w| w.text.as_str()).collect();
        scene
            .lanes
            .entry(LaneKind::Captions)
            .or_default()
            .push(Block {
                from: caption.from.0 as f64,
                to: caption.to.0 as f64,
                row: 0,
                kind: Kind::Caption,
                target: caption_target(caption),
                label: text.join(" "),
                media: None,
                start: Ticks::ZERO,
                speed_percent: 100,
                claude: false,
                good: false,
            });
    }

    for slice in &t.slices {
        let Some(stretch) = layout.slice(t, slice.id) else {
            continue;
        };
        scene.stretches.push(Block {
            from: stretch.from.0 as f64,
            to: stretch.to.0 as f64,
            row: 0,
            kind: Kind::Stretch,
            target: Target::Stretch(slice.id),
            label: slice.name.clone(),
            media: None,
            start: Ticks::ZERO,
            speed_percent: 100,
            claude: false,
            good: slice.state == SliceState::Good,
        });
    }
    scene
}

fn caption_target(caption: &Caption) -> Target {
    let key =
        |word: Option<&editor_core::captions::CaptionWord>| word.map_or(WordKey(0), |w| w.key);
    Target::Caption(
        caption.clip,
        key(caption.words.first()),
        key(caption.words.last()),
    )
}

fn item_block(
    project: &Project,
    item: &Item,
    from: Frames,
    to: Frames,
    row: u8,
    claude: bool,
) -> Block {
    let (kind, media, start) = match &item.what {
        What::Picture { media, from, .. } => (Kind::Image, Some(*media), *from),
        What::Text { .. } => (Kind::Text, None, Ticks::ZERO),
        What::Sound { media, from, .. } => (Kind::Sound, Some(*media), *from),
        _ => (Kind::Effect, None, Ticks::ZERO),
    };
    let label = match &item.what {
        What::Text { text, .. } => text.clone(),
        What::Picture { .. } | What::Sound { .. } => {
            editor_core::review::name_of(project, &item.what)
        }
        effect => editor_ui_state::placing::effect_name(effect),
    };
    Block {
        from: from.0 as f64,
        to: to.0 as f64,
        row,
        kind,
        target: Target::Item(item.id),
        label,
        media,
        start,
        speed_percent: 100,
        claude,
        good: false,
    }
}

impl Scene {
    /// The blocks of a lane that touch the places `from` to `to`. Main is in order, so it is found by
    /// bisection; that is what keeps 1,000 clips cheap.
    pub fn visible<'a>(
        &'a self,
        lane: LaneKind,
        from: f64,
        to: f64,
    ) -> impl Iterator<Item = &'a Block> + 'a {
        let all: &[Block] = match lane {
            LaneKind::Main => &self.main,
            other => self.lanes.get(&other).map_or(&[], Vec::as_slice),
        };
        let sorted = lane == LaneKind::Main;
        let skip = if sorted {
            all.partition_point(|b| b.to < from)
        } else {
            0
        };
        all[skip..]
            .iter()
            .take_while(move |b| !sorted || b.from <= to)
            .filter(move |b| b.to >= from && b.from <= to)
    }

    /// Captions closer than 48 px on average give way to one quiet band, which is one thing to click.
    /// What is drawn and what is clicked must agree, so both ask here.
    pub fn captions_are_a_band(&self, from: f64, to: f64, pixels_per_frame: f64) -> bool {
        let (mut count, mut total) = (0usize, 0.0);
        for b in self.visible(LaneKind::Captions, from, to) {
            count += 1;
            total += (b.to - b.from) * pixels_per_frame;
        }
        count > 0 && total / (count as f64) < QUIET_BAND
    }

    pub fn rows_of(&self, lane: LaneKind) -> u8 {
        self.rows.get(&lane).copied().unwrap_or(1)
    }

    /// What lies at pixel (`x`, `y`) of a row that is `height` pixels high.
    pub fn hit_row(
        &self,
        row: Row,
        view: &View,
        strip: &Strip,
        x: f64,
        y: f64,
        height: f64,
    ) -> Hit {
        match row {
            Row::Lane(lane) => self.hit(lane, view, strip, x, y, height),
            Row::Stretches => {
                let place = view.place(x);
                self.stretches
                    .iter()
                    .find(|b| place >= b.from && place < b.to)
                    .map_or(Hit::Empty, |b| match b.target {
                        Target::Stretch(id) => Hit::Stretch(id),
                        _ => Hit::Empty,
                    })
            }
        }
    }

    /// The block at pixel (`x`, `y`) of a lane that is `height` pixels high. On the Captions lane a
    /// click within `CAPTION_REACH` pixels of a caption chooses it, so that one drawn 1 px wide in a
    /// band can still be picked; the nearest wins, and a later one on a tie.
    pub fn block_under(
        &self,
        lane: LaneKind,
        view: &View,
        x: f64,
        y: f64,
        height: f64,
    ) -> Option<&Block> {
        let place = view.place(x);
        let rows = self.rows_of(lane) as f64;
        let row_height = height / rows;
        let row = ((height - y) / row_height).floor().clamp(0.0, rows - 1.0) as u8;
        if lane == LaneKind::Captions {
            let reach = CAPTION_REACH / view.pixels_per_frame;
            let away = |b: &Block| {
                if place < b.from {
                    b.from - place
                } else if place >= b.to {
                    place - b.to + 1e-9
                } else {
                    0.0
                }
            };
            return self
                .visible(lane, place - reach, place + reach)
                .filter(|b| away(b) <= reach)
                .min_by(|a, b| away(a).total_cmp(&away(b)).then(b.from.total_cmp(&a.from)));
        }
        // Later blocks are in front.
        self.visible(lane, place, place)
            .filter(|b| place >= b.from && place < b.to && (lane == LaneKind::Main || b.row == row))
            .last()
    }

    /// What lies at pixel (`x`, `y`) of a lane that is `height` pixels high.
    pub fn hit(
        &self,
        lane: LaneKind,
        view: &View,
        strip: &Strip,
        x: f64,
        y: f64,
        height: f64,
    ) -> Hit {
        let place = view.place(x);
        if lane == LaneKind::Main {
            // A cut mark hangs from the top of the lane and is on top of the clips.
            let reach = CUT_REACH / view.pixels_per_frame;
            let marked = self
                .cuts
                .iter()
                .filter(|c| (c.at - place).abs() <= reach && y <= 16.0)
                .min_by(|a, b| (a.at - place).abs().total_cmp(&(b.at - place).abs()));
            if let Some(cut) = marked {
                return Hit::Cut(cut.pieces.clone());
            }
        }
        let Some(block) = self.block_under(lane, view, x, y, height) else {
            return Hit::Empty;
        };
        match &block.target {
            Target::Clip(id) => {
                let (left, right) = (view.x_of(block.from), view.x_of(block.to));
                let reach = EDGE.min((right - left) / 3.0);
                if block.kind != Kind::Gap && x - left < reach {
                    Hit::Edge(*id, Edge::Start)
                } else if block.kind != Kind::Gap && right - x < reach {
                    Hit::Edge(*id, Edge::End)
                } else {
                    Hit::Clip(*id)
                }
            }
            Target::Item(id) => Hit::Item(*id),
            Target::Caption(clip, first, last) => Hit::Caption(*clip, *first, *last),
            Target::Stretch(id) => Hit::Stretch(*id),
            Target::Raw(index) => match strip.at(place) {
                Some(Spot::Raw { at, .. }) => Hit::Raw { index: *index, at },
                _ => Hit::Empty,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::library::Span;
    use editor_core::{
        Command, InsertAt, Media, MediaKind, Rate, RawPart, TimelineId, apply, library::Library,
        strip,
    };

    /// A project with a raw hour, a reel of two clips cut out of it, and a cut in the first.
    fn project() -> (Project, TimelineId) {
        let mut p = Project::new("t");
        let id = p.timelines[0].id;
        p.media.push(std::sync::Arc::new(Media {
            id: MediaId(1),
            name: "stream.mp4".into(),
            path: "x".into(),
            fingerprint: String::new(),
            kind: MediaKind::Video {
                length: Ticks::from_seconds(3600.0),
                rate: Rate::THIRTY,
                width: 1920,
                height: 1080,
                has_sound: true,
            },
            word_fixes: vec![],
        }));
        let lib = Library::default();
        let span = |a: f64, b: f64| Span {
            from: Ticks::from_seconds(a),
            to: Ticks::from_seconds(b),
        };
        apply(
            &mut p,
            &lib,
            editor_core::apply::By::PERSON,
            &Command::AddRaw {
                timeline: id,
                part: RawPart {
                    media: MediaId(1),
                    span: span(0.0, 3600.0),
                },
            },
        )
        .unwrap();
        for (a, b) in [(0.0, 20.0), (100.0, 110.0)] {
            for c in editor_core::add_to_reel(id, MediaId(1), span(a, b), InsertAt::End, None) {
                apply(&mut p, &lib, editor_core::apply::By::PERSON, &c).unwrap();
            }
        }
        (p, id)
    }

    fn scene_of(p: &Project, id: TimelineId, squeeze: f64) -> (Scene, Strip, View) {
        let t = p.timeline(id).unwrap();
        let layout = editor_core::lay_out(t);
        let s = strip(t, layout.length, squeeze);
        let (ppf, sq) = s.fit(1200.0);
        let s = strip(t, layout.length, sq);
        let view = View {
            from: 0.0,
            pixels_per_frame: ppf,
            width: 1200.0,
            squeeze: sq,
        };
        (build(p, t, &layout, &s, &Marks::default(), &[]), s, view)
    }

    #[test]
    fn the_raw_footage_is_the_last_block_of_main_and_starts_where_the_reel_ends() {
        let (p, id) = project();
        let (scene, ..) = scene_of(&p, id, 1.0);
        let raw = scene.main.last().unwrap();
        assert_eq!(raw.kind, Kind::Raw);
        assert_eq!(scene.main[scene.main.len() - 2].to, raw.from);
        assert_eq!(raw.label, "Not edited yet, 1:50 to 1:00:00");
        // The first clip names its file, the second says how long it lasts.
        assert_eq!(scene.main[0].label, "stream.mp4");
        assert_eq!(scene.main[1].label, "0:10");
    }

    #[test]
    fn a_clip_after_the_first_is_named_by_its_first_words() {
        let (p, id) = project();
        let t = p.timeline(id).unwrap();
        let layout = editor_core::lay_out(t);
        let second = layout.clips[1];
        let said = |text: &str| editor_core::captions::CaptionWord {
            key: editor_core::WordKey(0),
            from: second.from,
            text: text.into(),
        };
        let captions = [Caption {
            clip: second.id,
            from: second.from,
            to: second.to,
            words: vec![said("Get"), said("ready.")],
        }];
        let s = strip(t, layout.length, 1.0);
        let scene = build(&p, t, &layout, &s, &Marks::default(), &captions);
        assert_eq!(scene.main[0].label, "stream.mp4");
        assert_eq!(scene.main[1].label, "Get ready.");
    }

    #[test]
    fn a_click_finds_what_is_under_it() {
        let (p, id) = project();
        let (scene, s, view) = scene_of(&p, id, 1.0);
        let t = p.timeline(id).unwrap();
        let first = t.main[0].id;
        let middle = view.x_of(scene.main[0].to / 2.0);
        assert_eq!(
            scene.hit(LaneKind::Main, &view, &s, middle, 40.0, 72.0),
            Hit::Clip(first)
        );
        let left = view.x_of(scene.main[0].from) + 2.0;
        assert_eq!(
            scene.hit(LaneKind::Main, &view, &s, left, 40.0, 72.0),
            Hit::Edge(first, Edge::Start)
        );
        let in_raw = view.x_of(scene.main[2].from) + 10.0;
        let Hit::Raw { index, at } = scene.hit(LaneKind::Main, &view, &s, in_raw, 40.0, 72.0)
        else {
            panic!("not raw");
        };
        assert_eq!(index, 0);
        assert!(at >= Ticks::from_seconds(110.0));
        assert_eq!(
            scene.hit(LaneKind::Main, &view, &s, 1199.9, 40.0, 72.0),
            Hit::Raw {
                index: 0,
                at: match s.at(view.place(1199.9)) {
                    Some(Spot::Raw { at, .. }) => at,
                    _ => panic!(),
                }
            }
        );
        assert_eq!(
            scene.hit(LaneKind::Text, &view, &s, middle, 10.0, 26.0),
            Hit::Empty
        );
    }

    #[test]
    fn a_cut_is_found_near_the_top_and_wins_over_the_clip_under_it() {
        let (mut p, id) = project();
        let first = p.timeline(id).unwrap().main[0].id;
        let lib = Library::default();
        apply(
            &mut p,
            &lib,
            editor_core::apply::By::CLAUDE,
            &Command::Cut {
                clip: first,
                spans: vec![Span {
                    from: Ticks::from_seconds(5.0),
                    to: Ticks::from_seconds(8.0),
                }],
                why: "said twice".into(),
            },
        )
        .unwrap();
        let (scene, s, view) = scene_of(&p, id, 1.0);
        assert_eq!(scene.cuts.len(), 1);
        let x = view.x_of(scene.cuts[0].at);
        assert!(matches!(
            scene.hit(LaneKind::Main, &view, &s, x + 2.0, 5.0, 72.0),
            Hit::Cut(pieces) if pieces.len() == 1
        ));
        // Lower down, the same pixel is the clip again.
        assert!(!matches!(
            scene.hit(LaneKind::Main, &view, &s, x + 2.0, 50.0, 72.0),
            Hit::Cut(_)
        ));
    }

    #[test]
    fn the_thin_line_of_stretches_finds_its_stretch() {
        let (mut p, id) = project();
        let lib = Library::default();
        let slice = editor_core::Slice {
            id: editor_core::SliceId(0),
            name: "0:00 to 30:00".into(),
            why: String::new(),
            source: None,
            state: SliceState::Kept,
            by_hand: vec![],
        };
        apply(
            &mut p,
            &lib,
            editor_core::apply::By::PERSON,
            &Command::AddSlices {
                timeline: id,
                slices: vec![slice],
            },
        )
        .unwrap();
        let slice = p.timeline(id).unwrap().slices[0].id;
        let span = Span {
            from: Ticks::from_seconds(200.0),
            to: Ticks::from_seconds(210.0),
        };
        for c in editor_core::add_to_reel(id, MediaId(1), span, InsertAt::End, Some(slice)) {
            apply(&mut p, &lib, editor_core::apply::By::PERSON, &c).unwrap();
        }
        let (scene, s, view) = scene_of(&p, id, 1.0);
        assert_eq!(scene.stretches.len(), 1);
        let x = view.x_of(scene.stretches[0].from) + 3.0;
        assert_eq!(
            scene.hit_row(Row::Stretches, &view, &s, x, 5.0, 16.0),
            Hit::Stretch(slice)
        );
        assert_eq!(
            scene.hit_row(Row::Stretches, &view, &s, 1199.0, 5.0, 16.0),
            Hit::Empty
        );
    }

    #[test]
    fn only_what_is_in_view_is_asked_for() {
        let (p, id) = project();
        let (scene, ..) = scene_of(&p, id, 1.0);
        let early: Vec<_> = scene.visible(LaneKind::Main, 0.0, 10.0).collect();
        assert_eq!(early.len(), 1);
        assert_eq!(scene.visible(LaneKind::Main, 0.0, 1e9).count(), 3);
    }
}
