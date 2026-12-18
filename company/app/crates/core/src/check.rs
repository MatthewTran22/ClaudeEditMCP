//! Looks over a finished edit for things that will feel wrong. Used by Review, Export and Claude.

use serde::{Deserialize, Serialize};

use crate::layout::{Layout, runs_on};
use crate::library::Library;
use crate::project::*;
use crate::review::name_of;
use crate::time::Frames;
use crate::words::ends_sentence;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Warning {
    pub at: Frames,
    pub to: Frames,
    pub kind: WarningKind,
    /// "3 cuts close together. May feel choppy."
    pub message: String,
    pub clip: Option<ClipId>,
    pub item: Option<ItemId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WarningKind {
    /// Three or more joins close together.
    Choppy,
    /// A join inside a sentence.
    MidSentence,
    /// Two pieces of the same shot meet with the same framing.
    JumpCut,
    /// A title that is gone before it can be read.
    ShortText,
    /// Zoomed in further than the footage is sharp.
    Soft,
    /// Two things on one lane at the same time, or a sound over talking that will hide it.
    Overlap,
    /// Our captions on a picture that already has words.
    TwiceCaptioned,
    /// Footage in the edit whose words were never made: cuts in it cannot be checked, captions would be missing.
    NoWords,
    /// Split screens, characters, chat and the story: things that are not wrong but may not do what
    /// was meant (never an error, and never about what a picture shows).
    Creative,
}

/// Names things the way a person would: a slice by its name, a label by its text, with the id behind.
struct Names<'a> {
    project: &'a Project,
    t: &'a Timeline,
}

impl Names<'_> {
    fn slice(&self, id: SliceId) -> String {
        match self.t.slice(id) {
            Some(s) => format!("\"{}\" (s{})", s.name, id.0),
            None => format!("s{}", id.0),
        }
    }

    fn slice_of(&self, clip: ClipId) -> Option<SliceId> {
        self.t.clip(clip).and_then(|c| c.slice)
    }

    /// "In "the 80 nuggets order" (s3): ", or nothing for a clip that is in no slice.
    fn in_slice(&self, clip: ClipId) -> String {
        self.slice_of(clip)
            .map(|s| format!("In {}: ", self.slice(s)))
            .unwrap_or_default()
    }

    /// A thing on a lane: `label "Wait" (i24)`, `zoom 1.40x (i25)`, `boom.wav (i30)`.
    fn item(&self, id: ItemId) -> String {
        let Some(item) = self.t.item(id) else {
            return format!("i{}", id.0);
        };
        let name = match &item.what {
            What::Text { text, .. } => format!("label \"{text}\""),
            what => name_of(self.project, what),
        };
        format!("{name} (i{})", id.0)
    }

    /// The slice the clip an item is tied to belongs to.
    fn slice_of_item(&self, id: ItemId) -> Option<SliceId> {
        let item = self.t.item(id)?;
        match item.start {
            Anchor::Moment { clip, .. } => self.slice_of(clip),
            Anchor::Timeline(_) => None,
        }
    }

    /// " in "name" (s3)" after the name of an item, or nothing.
    fn item_in_slice(&self, id: ItemId) -> String {
        self.slice_of_item(id)
            .map(|s| format!(" in {}", self.slice(s)))
            .unwrap_or_default()
    }

    /// How a join between two clips is introduced.
    fn join(&self, a: &Clip, b: &Clip) -> String {
        match (a.slice, b.slice) {
            (x, y) if x == y => self.in_slice(b.id),
            (Some(x), Some(y)) => format!("Between {} and {}: ", self.slice(x), self.slice(y)),
            (Some(x), None) | (None, Some(x)) => format!("At the edge of {}: ", self.slice(x)),
            (None, None) => String::new(),
        }
    }
}

/// Joins closer together than this, three in a row, feel choppy. A starting guess from DESIGN.md.
const CLOSE: f64 = 4.5;
const SHORTEST_TEXT: f64 = 1.5;

pub fn check(project: &Project, library: &Library, t: &Timeline, layout: &Layout) -> Vec<Warning> {
    let names = Names { project, t };
    let mut found = Vec::new();
    let mut run: Vec<(Frames, ClipId)> = Vec::new();
    for pair in layout.clips.windows(2) {
        let (a, b) = (&t.main[pair[0].index], &t.main[pair[1].index]);
        if runs_on(a, b, t.rate) {
            continue;
        }
        if run
            .last()
            .is_some_and(|last| (pair[1].from - last.0).seconds(t.rate) >= CLOSE)
        {
            found.extend(choppy(&names, &run));
            run.clear();
        }
        run.push((pair[1].from, pair[1].id));
    }
    found.extend(choppy(&names, &run));

    for placed in &layout.items {
        let item = &t.items[placed.index];
        if matches!(item.what, What::Text { .. })
            && (placed.to - placed.from).seconds(t.rate) < SHORTEST_TEXT
        {
            let message = format!(
                "The {}{} is gone before it can be read.",
                names.item(item.id),
                names.item_in_slice(item.id)
            );
            found.push(Warning {
                at: placed.from,
                to: placed.to,
                kind: WarningKind::ShortText,
                message,
                clip: None,
                item: Some(item.id),
            });
        }
    }
    let captioned = |c: &&Clip| {
        c.media()
            .and_then(|m| library.facts.get(&m))
            .and_then(|f| f.words_on_picture)
            == Some(true)
    };
    if t.captions.on
        && let Some(clip) = t.main.iter().filter(|c| c.is_live()).find(captioned)
    {
        let message = "This video already has words on the picture. Turn captions off?".to_string();
        found.push(Warning {
            at: Frames::ZERO,
            to: layout.length,
            kind: WarningKind::TwiceCaptioned,
            message,
            clip: Some(clip.id),
            item: None,
        });
    }
    found.extend(missing_words(&names, library, t, layout));
    found.extend(joins(&names, library, t, layout));
    found.extend(soft(&names, t, layout));
    found.extend(overlaps(&names, library, t, layout));
    found.extend(sentence_edges(&names, library, layout));
    found.extend(cuts_printed_words(&names, library, layout));
    found.extend(creative(&names, t, layout));
    found.extend(covers_printed_words(&names, library, t, layout));
    found.extend(animated_crops(&names, library, t, layout));
    found.sort_by_key(|w| (w.at, w.to));
    found
}

/// Footage in the main lane whose words were never made. Words are made when someone asks, so this is
/// normal for a long recording, but cuts there cannot be checked and captions would be missing.
fn missing_words(names: &Names, library: &Library, t: &Timeline, layout: &Layout) -> Vec<Warning> {
    let mut found = Vec::new();
    let mut told = std::collections::HashSet::new();
    for placed in &layout.clips {
        let clip = &t.main[placed.index];
        let Some(id) = clip.media() else { continue };
        let Some(media) = names.project.media(id) else {
            continue;
        };
        let is_app_sound = library
            .sounds
            .iter()
            .any(|s| s.media.fingerprint == media.fingerprint);
        if !media.kind.has_sound() || is_app_sound {
            continue;
        }
        let end = clip.end(t.rate);
        if library
            .speech
            .get(&id)
            .is_some_and(|s| s.covers(clip.start, end))
            || !told.insert(id)
        {
            continue;
        }
        let what = if t.captions.on {
            "Cuts there cannot be checked, and the captions will be missing there."
        } else {
            "Cuts there cannot be checked."
        };
        found.push(Warning {
            at: placed.from,
            to: placed.to,
            kind: WarningKind::NoWords,
            message: format!(
                "The words of {} are not made for {} to {}. {what} Get the words for this stretch first.",
                media.name,
                crate::words::clock(clip.start),
                crate::words::clock(end),
            ),
            clip: Some(clip.id),
            item: None,
        });
    }
    found
}

fn choppy(names: &Names, run: &[(Frames, ClipId)]) -> Option<Warning> {
    let (first, last) = (run.first()?, run.last()?);
    let place = names
        .slice_of(first.1)
        .map(|s| format!(" in {}", names.slice(s)))
        .unwrap_or_default();
    let message = format!("{} cuts close together{place}. May feel choppy.", run.len());
    (run.len() >= 3).then_some(Warning {
        at: first.0,
        to: last.0,
        kind: WarningKind::Choppy,
        message,
        clip: Some(first.1),
        item: None,
    })
}

// ---- Joins: mid-sentence cuts and jump cuts ----

/// A word that goes on past a cut by more than this was cut in half.
const HALF_WORD: f64 = 0.04;
/// A next word this close to the cut means the speaker was still going.
const STILL_TALKING: f64 = 0.6;
/// A fade or a change of look this many frames long hides a jump.
const HIDES: Frames = Frames(3);

fn joins(names: &Names, library: &Library, t: &Timeline, layout: &Layout) -> Vec<Warning> {
    let project = names.project;
    let mut found = Vec::new();
    for pair in layout.clips.windows(2) {
        let (a, b) = (&t.main[pair[0].index], &t.main[pair[1].index]);
        if runs_on(a, b, t.rate) {
            continue;
        }
        let join = pair[1].from;
        let who = names.join(a, b);
        let warn = |kind, message: &str| Warning {
            at: join,
            to: join,
            kind,
            message: format!("{who}{message}"),
            clip: Some(b.id),
            item: None,
        };
        if let Some(what) = lands_inside(library, t.rate, a, b) {
            found.push(warn(WarningKind::MidSentence, what));
        }
        if jump_is_visible(project, t, layout, a, b, join) {
            found.push(warn(WarningKind::JumpCut, "Two pieces of the same shot meet with the same framing. Zoom a little differently, or put something over the join."));
        }
    }
    found
}

/// Whether the cut between two clips lands inside a sentence or a word, and what to say about it.
fn lands_inside(
    library: &Library,
    rate: crate::time::Rate,
    a: &Clip,
    b: &Clip,
) -> Option<&'static str> {
    if let Source::Media(id) = a.source
        && let Some(speech) = library.speech.get(&id)
    {
        let end = a.end(rate);
        let at = speech.words.partition_point(|w| w.middle() < end);
        if at > 0 && at < speech.words.len() {
            let (last, next) = (&speech.words[at - 1], &speech.words[at]);
            let inside = last.middle() >= a.start;
            if inside && (last.end - end).seconds() > HALF_WORD {
                return Some("This cut lands in the middle of a word.");
            }
            if inside
                && !crate::words::ends_sentence(&last.text)
                && (next.start - last.end).seconds() < STILL_TALKING
            {
                return Some(
                    "The sentence is cut off here. Let the speaker finish, or cut after the last word.",
                );
            }
        }
    }
    if let Source::Media(id) = b.source
        && let Some(speech) = library.speech.get(&id)
    {
        let at = speech.words.partition_point(|w| w.middle() < b.start);
        if at > 0 && at < speech.words.len() && speech.words[at].middle() < b.end(rate) {
            let (before, first) = (&speech.words[at - 1], &speech.words[at]);
            if (first.start - b.start).seconds() < -HALF_WORD {
                return Some("The next piece starts in the middle of a word.");
            }
            if !crate::words::ends_sentence(&before.text)
                && (first.start - before.end).seconds() < STILL_TALKING
            {
                return Some("The next piece starts in the middle of a sentence.");
            }
        }
    }
    None
}

/// Two pieces of one file with the same framing, and nothing to hide the join.
fn jump_is_visible(
    project: &Project,
    t: &Timeline,
    layout: &Layout,
    a: &Clip,
    b: &Clip,
    join: Frames,
) -> bool {
    let same_file =
        matches!((&a.source, &b.source), (Source::Media(x), Source::Media(y)) if x == y);
    let is_video = a
        .media()
        .and_then(|m| project.media(m))
        .is_some_and(|m| matches!(m.kind, MediaKind::Video { .. }));
    let near = |p: f32, q: f32| (p - q).abs() < 0.05;
    let same_framing = near(a.framing.scale, b.framing.scale)
        && near(a.framing.x, b.framing.x)
        && near(a.framing.y, b.framing.y);
    if !same_file
        || !is_video
        || !same_framing
        || b.sound_early > Frames::ZERO
        || a.fade_out >= HIDES
        || b.fade_in >= HIDES
    {
        return false;
    }
    let covers = |lane: LaneKind, what: &What, from: Frames, to: Frames| {
        let hides = match lane {
            LaneKind::Effects => matches!(
                what,
                What::Zoom { .. } | What::Flash { .. } | What::Black { .. } | What::Shake { .. }
            ),
            LaneKind::Overlay => true,
            _ => false,
        };
        hides && from <= join + HIDES && to >= join - HIDES
    };
    !layout
        .items
        .iter()
        .any(|p| covers(t.items[p.index].lane, &t.items[p.index].what, p.from, p.to))
}

// ---- Zoomed in further than the footage is sharp ----

/// How far a picture of this height may be enlarged before it looks soft.
fn sharp_limit(height: u32) -> f32 {
    match height {
        0..=480 => 1.7,
        481..=720 => 2.2,
        721..=1080 => 2.6,
        _ => 3.5,
    }
}

fn soft(names: &Names, t: &Timeline, layout: &Layout) -> Vec<Warning> {
    let project = names.project;
    let mut found = Vec::new();
    let height_of = |clip: &Clip| {
        clip.media()
            .and_then(|m| project.media(m))
            .and_then(|m| m.kind.size())
            .map(|(_, h)| h)
    };
    let message = |limit: f32| {
        format!(
            "Zoomed in further than this footage is sharp (about {limit:.1}x). It will look soft."
        )
    };
    for placed in &layout.clips {
        let clip = &t.main[placed.index];
        let Some(height) = height_of(clip) else {
            continue;
        };
        let limit = sharp_limit(height);
        if clip.framing.scale > limit {
            found.push(Warning {
                at: placed.from,
                to: placed.to,
                kind: WarningKind::Soft,
                message: format!("{}{}", names.in_slice(clip.id), message(limit)),
                clip: Some(clip.id),
                item: None,
            });
        }
    }
    for placed in &layout.items {
        let item = &t.items[placed.index];
        let What::Zoom { amount, .. } = item.what else {
            continue;
        };
        // The strongest enlargement under it: the zoom, on top of the clip's own framing.
        let first = layout.clips.partition_point(|c| c.to <= placed.from);
        let under = layout.clips[first..]
            .iter()
            .take_while(|c| c.from < placed.to);
        let worst = under
            .filter_map(|c| {
                height_of(&t.main[c.index])
                    .map(|h| (amount * t.main[c.index].framing.scale, sharp_limit(h)))
            })
            .max_by(|x, y| (x.0 / x.1).total_cmp(&(y.0 / y.1)));
        if let Some((total, limit)) = worst.filter(|(total, limit)| total > limit) {
            let message = format!(
                "{}{}: {} Together with the clip's own zoom it is {total:.1}x.",
                names.item(item.id),
                names.item_in_slice(item.id),
                message(limit)
            );
            found.push(Warning {
                at: placed.from,
                to: placed.to,
                kind: WarningKind::Soft,
                message,
                clip: None,
                item: Some(item.id),
            });
        }
    }
    found
}

// ---- Splits, characters, chat and the story ----

/// About one creative fill every this many seconds is the guide; closer than half of it is flagged.
pub const FILL_EVERY: f64 = 30.0;
/// The longest an edit should be. Over it is a warning, never a refusal.
pub const LONGEST_VIDEO: f64 = 2.0 * 3600.0;

/// Things on top that sit on the words the stream printed on its own picture (T9).
fn covers_printed_words(
    names: &Names,
    library: &Library,
    t: &Timeline,
    layout: &Layout,
) -> Vec<Warning> {
    let mut found = Vec::new();
    for placed in &layout.items {
        let item = &t.items[placed.index];
        if item.inside.is_some() {
            continue;
        }
        let ratio = t.shape.ratio();
        let (y, half) = match &item.what {
            What::Text { place, look, .. } => (place.y, look.size * 0.7),
            What::Chat { place, size, .. } => (place.y, size * 1.35 * 3.5),
            What::Character { place, .. } => (place.y, place.width * ratio / 2.0),
            _ => continue,
        };
        let Some(clip) = layout.clip_at(placed.from).map(|c| &t.main[c.index]) else {
            continue;
        };
        let band = clip
            .media()
            .and_then(|m| library.facts.get(&m))
            .and_then(|f| f.words_band);
        if let Some((top, bottom)) = band
            && y - half < bottom
            && y + half > top
        {
            found.push(Warning {
                at: placed.from,
                to: placed.to,
                kind: WarningKind::Creative,
                message: format!(
                    "The {} covers the words printed on the picture (at {:.2} to {:.2} of its height).",
                    names.item(item.id),
                    top,
                    bottom
                ),
                clip: Some(clip.id),
                item: Some(item.id),
            });
        }
    }
    found
}

/// An animated crop that, at one of its keys, cuts off the face, when the picture's face box is known.
fn animated_crops(names: &Names, library: &Library, t: &Timeline, layout: &Layout) -> Vec<Warning> {
    use crate::animation::{Animated, Property, Target};
    let mut found = Vec::new();
    let resolve = layout.resolver(t);
    for a in &t.animations {
        if !matches!(a.property, Property::Crop(_) | Property::CellCrop(..)) {
            continue;
        }
        for frame in a.keys.iter().filter_map(|k| resolve(&k.at)) {
            let Some(on) = layout.clip_at(frame) else {
                continue;
            };
            let now = Animated::at(t, layout, frame);
            let clip = now.clips.get(&on.id).unwrap_or(&t.main[on.index]);
            let Some(face) = clip
                .media()
                .and_then(|m| library.facts.get(&m))
                .and_then(|f| f.face_box)
            else {
                continue;
            };
            let crop = match (a.property, a.target) {
                (Property::Crop(_), Target::Clip(id)) if id == clip.id => clip.crop,
                (Property::CellCrop(n, _), Target::Item(id)) => {
                    let item = now.items.get(&id).or_else(|| t.item(id));
                    match item.map(|i| &i.what) {
                        Some(What::Split { cells, .. }) => match cells.get(usize::from(n)) {
                            Some(cell) if cell.source == crate::creative::CellSource::Main => {
                                clip.crop.then(&cell.crop)
                            }
                            _ => continue,
                        },
                        _ => continue,
                    }
                }
                _ => continue,
            };
            let shown = crop.shown();
            let eps = 0.005;
            if shown.x > face.x + eps
                || shown.y > face.y + eps
                || shown.right() < face.right() - eps
                || shown.bottom() < face.bottom() - eps
            {
                let what = match a.target {
                    Target::Item(id) => names.item(id),
                    Target::Clip(id) => format!("clip c{}", id.0),
                };
                found.push(Warning {
                    at: frame,
                    to: frame,
                    kind: WarningKind::Creative,
                    message: format!(
                        "The animated crop of {what} ({}) cuts off the face at this key.",
                        a.property.name()
                    ),
                    clip: Some(clip.id),
                    item: match a.target {
                        Target::Item(id) => Some(id),
                        Target::Clip(_) => None,
                    },
                });
                break;
            }
        }
    }
    found
}

/// All the warnings of one kind as one entry, for a list that stays short: "106 jump cuts" once, with
/// where they start and end, the first message, and what they point at. In the order of first appearance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub kind: WarningKind,
    pub count: usize,
    pub at: Frames,
    pub to: Frames,
    pub first: String,
    pub clips: Vec<ClipId>,
    pub items: Vec<ItemId>,
}

pub fn grouped(warnings: &[Warning]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for w in warnings {
        let group = match groups.iter().position(|g| g.kind == w.kind) {
            Some(i) => &mut groups[i],
            None => {
                groups.push(Group {
                    kind: w.kind,
                    count: 0,
                    at: w.at,
                    to: w.to,
                    first: w.message.clone(),
                    clips: Vec::new(),
                    items: Vec::new(),
                });
                groups.last_mut().expect("just pushed")
            }
        };
        group.count += 1;
        group.at = group.at.min(w.at);
        group.to = group.to.max(w.to);
        group.clips.extend(w.clip);
        group.items.extend(w.item);
    }
    groups
}

fn creative(names: &Names, t: &Timeline, layout: &Layout) -> Vec<Warning> {
    let mut found = Vec::new();
    let warn = |at, to, item: Option<ItemId>, message: String| Warning {
        at,
        to,
        kind: WarningKind::Creative,
        message,
        clip: None,
        item,
    };
    let mut fills: Vec<(Frames, Frames, ItemId)> = Vec::new();
    for placed in &layout.items {
        let item = &t.items[placed.index];
        match &item.what {
            What::Split {
                length_in,
                length_out,
                ..
            } => {
                fills.push((placed.from, placed.to, item.id));
                if *length_in + *length_out > placed.to - placed.from {
                    found.push(warn(
                        placed.from,
                        placed.to,
                        Some(item.id),
                        format!(
                            "The {} is shorter than its way in and way out together.",
                            names.item(item.id)
                        ),
                    ));
                }
            }
            What::Character { .. } | What::Chat { .. } => {
                fills.push((placed.from, placed.to, item.id))
            }
            _ => {}
        }
        // A thing inside a cell shows only while its split does.
        if let Some((split, _)) = item.inside
            && let Some(host) = layout.items.iter().find(|p| p.id == split)
            && (placed.from < host.from || placed.to > host.to)
        {
            found.push(warn(
                placed.from,
                placed.to,
                Some(item.id),
                format!(
                    "The {} is inside a split that is not there for all of it. It is hidden where the split is not.",
                    names.item(item.id)
                ),
            ));
        }
    }
    // Fills close together, grouped into one warning per run.
    fills.sort_by_key(|f| (f.0, f.2));
    let close = |a: Frames, b: Frames| (b - a).seconds(t.rate) < FILL_EVERY / 2.0;
    let mut i = 0;
    while i < fills.len() {
        let mut j = i;
        while j + 1 < fills.len() && close(fills[j].0, fills[j + 1].0) {
            j += 1;
        }
        if j > i {
            let end = fills[i..=j].iter().map(|f| f.1).max().unwrap_or(fills[j].1);
            found.push(warn(
                fills[i].0,
                end,
                Some(fills[i].2),
                format!(
                    "{} splits, characters or chats start within {:.0} seconds of each other. About one every {FILL_EVERY:.0} seconds reads best.",
                    j - i + 1,
                    (fills[j].0 - fills[i].0).seconds(t.rate)
                ),
            ));
        }
        i = j + 1;
    }
    // Length: only shorter than the recording, and a warning over two hours.
    let seconds = layout.main_length.seconds(t.rate);
    if seconds > LONGEST_VIDEO {
        found.push(warn(
            Frames::ZERO,
            layout.main_length,
            None,
            format!(
                "This edit is {:.0} h {:02.0} min long. Over 2 hours is more than most people watch.",
                (seconds / 3600.0).floor(),
                ((seconds % 3600.0) / 60.0).floor()
            ),
        ));
    }
    if let Some(story) = &t.story
        && story.length_goal > Frames::ZERO
    {
        let recording: f64 = {
            let mut seen: Vec<MediaId> = story.acts.iter().map(|a| a.from.0).collect();
            seen.sort();
            seen.dedup();
            seen.iter()
                .filter_map(|m| names.project.media(*m)?.kind.length())
                .map(|l| l.seconds())
                .sum()
        };
        let goal = story.length_goal.seconds(t.rate);
        if recording > 0.0 && goal >= recording {
            found.push(warn(
                Frames::ZERO,
                Frames::ZERO,
                None,
                "The story's length is not shorter than the recording it comes from.".into(),
            ));
        }
        if goal > LONGEST_VIDEO {
            found.push(warn(
                Frames::ZERO,
                Frames::ZERO,
                None,
                "The story's length is over 2 hours.".into(),
            ));
        }
    }
    found
}

// ---- Things on top of each other ----

/// Two of the same thing at the same time and place on one lane, and sounds that hide talking.
fn overlaps(names: &Names, library: &Library, t: &Timeline, layout: &Layout) -> Vec<Warning> {
    let project = names.project;
    let mut found = Vec::new();
    let mut order: Vec<usize> = (0..layout.items.len()).collect();
    order.sort_by_key(|&i| layout.items[i].from);
    for (n, &i) in order.iter().enumerate() {
        let (a, item_a) = (&layout.items[i], &t.items[layout.items[i].index]);
        for &j in &order[n + 1..] {
            let (b, item_b) = (&layout.items[j], &t.items[layout.items[j].index]);
            if b.from >= a.to {
                break;
            }
            let shared = (a.to.min(b.to) - b.from).seconds(t.rate);
            if item_a.lane != item_b.lane || shared < 0.3 {
                continue;
            }
            let message = match (&item_a.what, &item_b.what) {
                (What::Text { place: p, .. }, What::Text { place: q, .. })
                    if (p.y - q.y).abs() < 0.1 =>
                {
                    "Two texts are on screen in the same place at the same time."
                }
                (What::Picture { place: p, .. }, What::Picture { place: q, .. })
                    if (p.x - q.x).abs() < (p.width + q.width) / 2.0
                        && (p.y - q.y).abs() < 0.25 =>
                {
                    "Two pictures cover each other."
                }
                (What::Sound { .. }, What::Sound { .. })
                    if item_a.lane == LaneKind::SoundEffects =>
                {
                    "Two sound effects play at the same time."
                }
                _ => continue,
            };
            found.push(Warning {
                at: b.from,
                to: a.to.min(b.to),
                kind: WarningKind::Overlap,
                message: format!(
                    "{} and {}{}: {message}",
                    names.item(item_a.id),
                    names.item(item_b.id),
                    names.item_in_slice(item_b.id)
                ),
                clip: None,
                item: Some(item_b.id),
            });
        }
    }
    for placed in &layout.items {
        let item = &t.items[placed.index];
        let What::Sound {
            volume,
            talk_percent,
            under_talk_percent,
            ..
        } = item.what
        else {
            continue;
        };
        if (placed.to - placed.from).seconds(t.rate) < 0.3
            || !said_between(project, library, t, layout, placed.from, placed.to)
        {
            continue;
        }
        let lane = f32::from(t.lane(item.lane).volume) / 100.0;
        let sound = f32::from(volume) * f32::from(under_talk_percent) / 100.0 * lane;
        let talk = f32::from(talk_percent);
        let message = if sound > talk * 2.0 && sound >= 60.0 {
            "This sound is much louder than the talking under it. Words may be lost. Lower it, or lower the talking less."
        } else if item.lane == LaneKind::SoundEffects && sound * 3.0 < talk {
            "This sound effect is much quieter than the talking, so it will hardly be heard."
        } else {
            continue;
        };
        found.push(Warning {
            at: placed.from,
            to: placed.to,
            kind: WarningKind::Overlap,
            message: format!(
                "{}{}: {message}",
                names.item(item.id),
                names.item_in_slice(item.id)
            ),
            clip: None,
            item: Some(item.id),
        });
    }
    found
}

/// Whether anybody talks in the video between two frames.
fn said_between(
    project: &Project,
    library: &Library,
    t: &Timeline,
    layout: &Layout,
    from: Frames,
    to: Frames,
) -> bool {
    let first = layout.clips.partition_point(|c| c.to <= from);
    layout.clips[first..]
        .iter()
        .take_while(|c| c.from < to)
        .any(|placed| {
            let clip = &t.main[placed.index];
            let Source::Media(id) = clip.source else {
                return false;
            };
            let Some(speech) = library.speech.get(&id) else {
                return false;
            };
            let (a, b) = (
                from.max(placed.from) - placed.from,
                to.min(placed.to) - placed.from,
            );
            project.media(id).is_some()
                && !crate::words::words_in(
                    speech,
                    clip.footage_at(a, t.rate),
                    clip.footage_at(b, t.rate),
                )
                .is_empty()
        })
}

// ---- The first and last line of the video and of each slice ----

/// Words said by a clip, with the word before it. None for a clip without heard words.
struct Said<'a> {
    words: &'a [crate::library::Word],
    before: Option<&'a crate::library::Word>,
}

fn said_by<'a>(library: &'a Library, t: &Timeline, clip: &Clip) -> Option<Said<'a>> {
    let Source::Media(id) = clip.source else {
        return None;
    };
    let speech = library.speech.get(&id)?;
    // Words with no punctuation at all cannot be judged.
    if !speech.words.iter().any(|w| ends_sentence(&w.text)) {
        return None;
    }
    let end = clip.end(t.rate);
    let a = speech.words.partition_point(|w| w.middle() < clip.start);
    let b = speech.words.partition_point(|w| w.middle() < end);
    Some(Said {
        words: &speech.words[a..b.max(a)],
        before: a.checked_sub(1).and_then(|n| speech.words.get(n)),
    })
}

/// A person hears the opening and the end of a video, and of each slice, as a whole sentence or as cut
/// off. A last sentence of one word after a finished one ("...again? Chat.") is a stray end. Two words
/// are let be: a short closing line ("No refunds.") is often the joke, and words cannot tell which.
///
/// A good slice is left out: the person watched its ends and said good, and Claude may not change them.
fn sentence_edges(names: &Names, library: &Library, layout: &Layout) -> Vec<Warning> {
    let t = names.t;
    let edge = |of: Option<SliceId>, first: bool| {
        let mut all = layout
            .clips
            .iter()
            .filter(|p| of.is_none_or(|s| t.main[p.index].slice == Some(s)));
        if first { all.next() } else { all.next_back() }
    };
    // The video, then each slice. A clip that is both is looked at once.
    let mut edges: Vec<(&crate::layout::PlacedClip, bool)> = Vec::new();
    let wanted = std::iter::once(None).chain(t.slices.iter().map(|s| Some(s.id)));
    for of in wanted {
        for first in [true, false] {
            if let Some(p) = edge(of, first)
                && !edges.iter().any(|(q, f)| q.id == p.id && *f == first)
            {
                edges.push((p, first));
            }
        }
    }
    let mut found = Vec::new();
    for (placed, first) in edges {
        let clip = &t.main[placed.index];
        let good = clip
            .slice
            .and_then(|s| t.slice(s))
            .is_some_and(|s| s.state == SliceState::Good);
        if good {
            continue;
        }
        let Some(said) = said_by(library, t, clip) else {
            continue;
        };
        let (Some(first_word), Some(last_word)) = (said.words.first(), said.words.last()) else {
            continue;
        };
        let who = match clip.slice {
            Some(s) => format!("{} ", names.slice(s)),
            None => "The video ".to_string(),
        };
        let say = |at: Frames, what: String| Warning {
            at,
            to: at,
            kind: WarningKind::MidSentence,
            message: format!("{who}{what}"),
            clip: Some(clip.id),
            item: None,
        };
        if first {
            if let Some(before) = said.before
                && !ends_sentence(&before.text)
                && (first_word.start - before.end).seconds() < 0.7
            {
                let opens: Vec<&str> = said.words.iter().take(4).map(|w| w.text.as_str()).collect();
                found.push(say(
                    placed.from,
                    format!(
                        "starts in the middle of a sentence, on \"{}\" (after \"{}\"). Start where the sentence begins, or after it.",
                        opens.join(" "),
                        before.text
                    ),
                ));
            }
        } else if !ends_sentence(&last_word.text) {
            found.push(say(
                placed.to,
                format!(
                    "ends on \"{}\", which is not the end of a sentence. End at the end of the sentence.",
                    last_word.text
                ),
            ));
        } else {
            let before_last = &said.words[..said.words.len() - 1];
            let finished = before_last.iter().rposition(|w| ends_sentence(&w.text));
            if let Some(n) = finished.filter(|n| before_last.len() - 1 == *n) {
                let tail: Vec<&str> = said.words[n + 1..]
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect();
                found.push(say(
                    placed.to,
                    format!(
                        "ends on a stray \"{}\" after the finished sentence ending \"{}\". End at the end of \"{}\".",
                        tail.join(" "),
                        said.words[n].text,
                        said.words[n].text
                    ),
                ));
            }
        }
    }
    found
}

// ---- Words printed on the picture ----

/// Where printed lines are on a picture that has them, as a part of its height. Nothing tells where
/// they are exactly, and captions sit low.
const PRINTED: (f32, f32) = (0.78, 0.97);

/// A reframe or a zoom that pushes the printed lines over the edge of the frame. The lines are in the
/// picture, so they move with the reframe, and the zoom then grows everything around its aim.
fn pushes_words_out(framing: Framing, zoom: Option<(f32, f32)>) -> bool {
    // Where the picture is, in the frame: its middle and its height.
    let size = framing.scale.max(1.0);
    let room = ((size - 1.0) / 2.0).max(0.0);
    let middle = 0.5 + ((0.5 - framing.y) * size).clamp(-room, room);
    [PRINTED.0, PRINTED.1].iter().any(|line| {
        let mut y = middle - size / 2.0 + line * size;
        if let Some((amount, aim)) = zoom {
            y = aim + (y - aim) * amount;
        }
        !(0.0..=1.0).contains(&y)
    })
}

fn cuts_printed_words(names: &Names, library: &Library, layout: &Layout) -> Vec<Warning> {
    let t = names.t;
    let printed = |clip: &Clip| {
        clip.media()
            .and_then(|m| library.facts.get(&m))
            .and_then(|f| f.words_on_picture)
            == Some(true)
    };
    // Something drawn over the whole stretch hides the printed lines.
    let covered = |from: Frames, to: Frames| {
        layout.items.iter().any(|p| {
            matches!(t.items[p.index].what, What::Cover { .. }) && p.from <= from && p.to >= to
        })
    };
    let mut found = Vec::new();
    for placed in &layout.clips {
        let clip = &t.main[placed.index];
        if printed(clip) && !covered(placed.from, placed.to) && pushes_words_out(clip.framing, None)
        {
            found.push(Warning {
                at: placed.from,
                to: placed.to,
                kind: WarningKind::Soft,
                message: format!(
                    "{}This reframe ({:.1}x) cuts through the words printed on the picture. Zoom less, aim lower, or cover them.",
                    names.in_slice(clip.id),
                    clip.framing.scale
                ),
                clip: Some(clip.id),
                item: None,
            });
        }
    }
    for placed in &layout.items {
        let item = &t.items[placed.index];
        let What::Zoom { amount, y, .. } = item.what else {
            continue;
        };
        if covered(placed.from, placed.to) {
            continue;
        }
        let first = layout.clips.partition_point(|c| c.to <= placed.from);
        let hit = layout.clips[first..]
            .iter()
            .take_while(|c| c.from < placed.to)
            .any(|c| {
                let clip = &t.main[c.index];
                printed(clip) && pushes_words_out(clip.framing, Some((amount, y)))
            });
        if hit {
            found.push(Warning {
                at: placed.from,
                to: placed.to,
                kind: WarningKind::Soft,
                message: format!(
                    "{}{} cuts through the words printed on the picture. Zoom less, aim it lower, or cover them.",
                    names.item(item.id),
                    names.item_in_slice(item.id)
                ),
                clip: None,
                item: Some(item.id),
            });
        }
    }
    found
}
