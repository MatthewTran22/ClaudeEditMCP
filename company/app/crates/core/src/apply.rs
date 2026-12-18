//! Turns a `Command` into a changed project. Every edit in the app goes through `apply`.

mod creative;
mod items;
mod main_lane;
mod range;
mod raw;
mod slices;

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::change::Author;
use crate::animation::*;
use crate::command::*;
use crate::creative::*;
use crate::library::Library;
use crate::project::*;
use crate::refused::{Refused, refused};
use crate::words;

pub use creative::leave_cell;
pub use items::copy;

/// Who asks for an edit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct By {
    pub author: Author,
    /// Claude may change what the person set by hand, because the person asked for it in chat.
    pub person_asked: bool,
    /// Seconds since 1970, for the bin. `editor-desk` fills it in.
    pub time: u64,
}

impl By {
    pub const PERSON: By = By {
        author: Author::Person,
        person_asked: false,
        time: 0,
    };
    pub const CLAUDE: By = By {
        author: Author::Claude,
        person_asked: false,
        time: 0,
    };

    fn must_respect_the_person(self) -> bool {
        self.author == Author::Claude && !self.person_asked
    }
}

/// What an edit made, for the one who asked.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Made {
    pub media: Vec<MediaId>,
    pub timelines: Vec<TimelineId>,
    /// New clips, and the pieces that a cut switched off.
    pub clips: Vec<ClipId>,
    pub items: Vec<ItemId>,
    /// New slices, in the order they were given.
    pub slices: Vec<SliceId>,
    /// New animations.
    pub animations: Vec<AnimationId>,
    /// Short sentences for the person, such as "Deleted clip and 2 things on it".
    pub notes: Vec<String>,
    /// What Claude wanted to change but the person had set by hand.
    pub left_alone: Vec<String>,
}

/// A timeline being changed, with everything an edit of it needs.
struct Edit<'a> {
    t: &'a mut Timeline,
    media: &'a [Arc<Media>],
    figures: &'a [Figure],
    library: &'a Library,
    next_id: &'a mut u32,
    by: By,
    made: Made,
}

/// Change a draft of the project. If this refuses, throw the draft away: it may be half changed.
///
/// Claude may not change a good slice, whatever the command is: that is checked here, once, by looking
/// at the good slices before and after.
pub fn apply(
    draft: &mut Project,
    library: &Library,
    by: By,
    command: &Command,
) -> Result<Made, Refused> {
    let hands = slices::before(draft, by);
    let made = run(draft, library, by, command)?;
    if let Some(hands) = hands {
        slices::guard(hands, draft, command)?;
    }
    Ok(made)
}

fn run(draft: &mut Project, library: &Library, by: By, command: &Command) -> Result<Made, Refused> {
    match command {
        Command::RenameProject { name } => {
            draft.name = name_from(name)?;
            Ok(Made::default())
        }

        Command::AddMedia { .. }
        | Command::RelinkMedia { .. }
        | Command::RemoveMedia { .. }
        | Command::EmptyBin
            if by.author == Author::Claude =>
        {
            Err(refused(
                "person_only",
                "Only the person can add, move or remove files, or empty the bin. Ask them to do it in the editor.",
            ))
        }
        Command::AddMedia { media } => {
            let id = MediaId(new_id(&mut draft.next_id));
            draft.media.push(Arc::new(Media {
                id,
                ..media.clone()
            }));
            Ok(Made {
                media: vec![id],
                ..Made::default()
            })
        }
        Command::AddLibrarySound { name } => {
            let sound = library
                .sounds
                .iter()
                .find(|s| s.name == *name)
                .ok_or_else(|| {
                    refused("no_such_sound", format!("There is no sound called {name}."))
                })?;
            if let Some(known) = draft
                .media
                .iter()
                .find(|m| m.fingerprint == sound.media.fingerprint)
            {
                return Ok(Made {
                    media: vec![known.id],
                    ..Made::default()
                });
            }
            let id = MediaId(new_id(&mut draft.next_id));
            draft.media.push(Arc::new(Media {
                id,
                ..sound.media.clone()
            }));
            Ok(Made {
                media: vec![id],
                ..Made::default()
            })
        }
        Command::RenameMedia { media, name } => {
            media_mut(draft, *media)?.name = name_from(name)?;
            Ok(Made::default())
        }
        Command::RelinkMedia {
            media,
            path,
            fingerprint,
            kind,
        } => {
            let m = media_mut(draft, *media)?;
            if std::mem::discriminant(&m.kind) != std::mem::discriminant(kind) {
                return Err(refused(
                    "wrong_kind",
                    format!("{path} is a different kind of file."),
                ));
            }
            m.path = path.clone();
            m.fingerprint = fingerprint.clone();
            m.kind = kind.clone();
            Ok(Made::default())
        }
        Command::RemoveMedia { media, with_clips } => remove_media(draft, *media, *with_clips),
        Command::FixWords {
            media,
            first,
            last,
            text,
        } => {
            fix_words(media_mut(draft, *media)?, *first, *last, text.as_deref());
            Ok(Made::default())
        }
        Command::FixEverywhere { media, heard, text } => {
            let speech = library.speech.get(media).ok_or_else(|| {
                refused(
                    "no_words",
                    "The words of this file are not written down yet.",
                )
            })?;
            let found = words::find_all(speech, heard);
            let m = media_mut(draft, *media)?;
            for (first, last) in &found {
                fix_words(m, *first, *last, Some(text));
            }
            Ok(Made {
                notes: vec![format!("Fixed in {} places", found.len())],
                ..Made::default()
            })
        }

        Command::NewTimeline { name, shape } => {
            let mut t = Timeline::new(TimelineId(new_id(&mut draft.next_id)), &name_from(name)?);
            if let Some(shape) = shape {
                t.shape = *shape;
                t.shape_chosen = true;
            }
            Ok(add_timeline(draft, t))
        }
        Command::CopyTimeline { timeline, name } => {
            let mut t = draft
                .timeline(*timeline)
                .ok_or_else(|| no_timeline(*timeline))?
                .as_ref()
                .clone();
            t.id = TimelineId(new_id(&mut draft.next_id));
            t.name = name_from(name)?;
            rename_contents(&mut t, &mut draft.next_id);
            Ok(add_timeline(draft, t))
        }
        Command::RenameTimeline { timeline, name } => edit(draft, library, by, *timeline, |e| {
            e.t.name = name_from(name)?;
            Ok(())
        }),
        Command::DeleteTimeline { timeline } => {
            let gone = draft
                .timeline(*timeline)
                .ok_or_else(|| no_timeline(*timeline))?
                .clone();
            draft.timelines.retain(|t| t.id != *timeline);
            draft.bin.push(Binned {
                timeline: gone,
                by: by.author,
                time: by.time,
            });
            if draft.timelines.is_empty() {
                // There is always one to work on.
                let id = TimelineId(new_id(&mut draft.next_id));
                return Ok(add_timeline(draft, Timeline::new(id, "Edit 1")));
            }
            Ok(Made::default())
        }
        Command::RestoreTimeline { timeline } => {
            let place = draft
                .bin
                .iter()
                .position(|b| b.timeline.id == *timeline)
                .ok_or_else(|| no_timeline(*timeline))?;
            draft.timelines.push(draft.bin.remove(place).timeline);
            Ok(Made {
                timelines: vec![*timeline],
                ..Made::default()
            })
        }
        Command::EmptyBin => {
            draft.bin.clear();
            Ok(Made::default())
        }
        Command::MoveTimeline { timeline, to } => {
            let from = draft
                .timelines
                .iter()
                .position(|t| t.id == *timeline)
                .ok_or_else(|| no_timeline(*timeline))?;
            let moved = draft.timelines.remove(from);
            draft
                .timelines
                .insert((*to).min(draft.timelines.len()), moved);
            Ok(Made::default())
        }
        Command::ChangeTimeline { timeline, to } => edit(draft, library, by, *timeline, |e| {
            change_timeline(e.t, to);
            Ok(())
        }),
        Command::SetLane { timeline, lane, to } => edit(draft, library, by, *timeline, |e| {
            e.t.lanes.insert(
                *lane,
                LaneSettings {
                    volume: to.volume.min(200),
                    ..*to
                },
            );
            Ok(())
        }),

        Command::AddSlices { timeline, slices } => {
            edit(draft, library, by, *timeline, |e| e.add_slices(slices))
        }
        Command::ChangeSlice { slice, to } => {
            let id = timeline_of_slice(draft, *slice)?;
            edit(draft, library, by, id, |e| e.change_slice(*slice, to))
        }
        Command::MoveSlice { slice, after } => {
            let id = timeline_of_slice(draft, *slice)?;
            edit(draft, library, by, id, |e| e.move_slice(*slice, *after))
        }
        Command::Insert {
            timeline,
            pieces,
            at,
            slice,
        } => edit(draft, library, by, *timeline, |e| match slice {
            Some(slice) => e.insert_in_slice(*slice, pieces, *at),
            None => e.insert(pieces, *at),
        }),
        Command::CutStretch {
            timeline,
            from,
            to,
            leave_gap,
            why,
        } => edit(draft, library, by, *timeline, |e| {
            e.cut_stretch(*from, *to, *leave_gap, why)
        }),
        Command::DeleteRange {
            timeline,
            from,
            to,
            why,
        } => edit(draft, library, by, *timeline, |e| {
            e.delete_range(*from, *to, why)
        }),
        Command::ShortenPauses {
            timeline,
            clips,
            strength,
        } => edit(draft, library, by, *timeline, |e| {
            e.shorten_pauses(clips, *strength)
        }),
        Command::AddRaw { timeline, part } => {
            edit(draft, library, by, *timeline, |e| e.add_raw(part))
        }
        Command::UseRaw {
            timeline,
            to,
            media,
        } => edit(draft, library, by, *timeline, |e| e.use_raw(*to, *media)),
        Command::RemoveRaw {
            timeline,
            media,
            span,
        } => edit(draft, library, by, *timeline, |e| {
            e.remove_raw(*media, *span)
        }),
        Command::MakeRaw { clips } => edit_clips(draft, library, by, clips, |e| e.make_raw(clips)),
        Command::SetStory { timeline, story } => {
            edit(draft, library, by, *timeline, |e| e.set_story(story))
        }
        Command::AddFigure { figure } => creative::add_figure(draft, figure),
        Command::ChangeFigure { figure } => creative::change_figure(draft, figure),
        Command::RemoveFigure { figure, with_uses } => {
            creative::remove_figure(draft, *figure, *with_uses)
        }
        Command::AddAnimation {
            timeline,
            target,
            property,
            keys,
            braces,
        } => edit(draft, library, by, *timeline, |e| {
            e.add_animation(*target, *property, keys, braces)
        }),
        Command::SetKeyframes { animation, keys } => {
            let id = timeline_of_animation(draft, *animation)?;
            edit(draft, library, by, id, |e| e.set_keyframes(*animation, keys))
        }
        Command::RemoveKeyframes { animation, which } => {
            let id = timeline_of_animation(draft, *animation)?;
            edit(draft, library, by, id, |e| e.remove_keyframes(*animation, which))
        }
        Command::SetBraces { animation, braces } => {
            let id = timeline_of_animation(draft, *animation)?;
            edit(draft, library, by, id, |e| e.set_braces(*animation, braces))
        }
        Command::RemoveAnimation { animation } => {
            let id = timeline_of_animation(draft, *animation)?;
            edit(draft, library, by, id, |e| e.remove_animation(*animation))
        }
        Command::AddItem { timeline, item } => {
            edit(draft, library, by, *timeline, |e| e.add_item(item))
        }
        Command::Paste { timeline, at, what } => {
            edit(draft, library, by, *timeline, |e| e.paste(*at, what))
        }

        Command::Split { clip, at } => {
            edit_clips(draft, library, by, &[*clip], |e| e.split(*clip, *at))
        }
        Command::Cut { clip, spans, why } => {
            edit_clips(draft, library, by, &[*clip], |e| e.cut(*clip, spans, why))
        }
        Command::Trim { clip, edge, to } => {
            edit_clips(draft, library, by, &[*clip], |e| e.trim(*clip, *edge, *to))
        }
        Command::Freeze { clip, at, length } => edit_clips(draft, library, by, &[*clip], |e| {
            e.freeze(*clip, *at, *length)
        }),
        Command::DetachSound { clip } => {
            edit_clips(draft, library, by, &[*clip], |e| e.detach_sound(*clip))
        }
        Command::EditCaption { clip, edit } => edit_clips(draft, library, by, &[*clip], |e| {
            e.edit_caption(*clip, edit)
        }),
        Command::Delete {
            clips,
            leave_gap,
            why,
        } => edit_clips(draft, library, by, clips, |e| {
            e.delete(clips, *leave_gap, why)
        }),
        Command::BringBack { clips } => {
            edit_clips(draft, library, by, clips, |e| e.bring_back(clips))
        }
        Command::Move { clips, after } => {
            edit_clips(draft, library, by, clips, |e| e.move_clips(clips, *after))
        }
        Command::ChangeClips { clips, to } => {
            edit_clips(draft, library, by, clips, |e| e.change_clips(clips, to))
        }

        Command::ChangeItem { item } => {
            edit_items(draft, library, by, &[item.id], |e| e.change_item(item))
        }
        Command::RemoveItems { items } => {
            edit_items(draft, library, by, items, |e| e.remove_items(items))
        }

        Command::LetClaudeChange { clips, items } => {
            for t in &mut draft.timelines {
                if clips.iter().any(|c| t.clip(*c).is_some())
                    || items.iter().any(|i| t.item(*i).is_some())
                {
                    let t = Arc::make_mut(t);
                    for clip in t.main.iter_mut().filter(|c| clips.contains(&c.id)) {
                        clip.by_hand.clear();
                        clip.kept.clear();
                    }
                    for item in t.items.iter_mut().filter(|i| items.contains(&i.id)) {
                        item.by_hand.clear();
                    }
                }
            }
            Ok(Made::default())
        }
    }
}

fn timeline_of_animation(draft: &Project, id: AnimationId) -> Result<TimelineId, Refused> {
    draft
        .timelines
        .iter()
        .find(|t| t.animation(id).is_some())
        .map(|t| t.id)
        .ok_or_else(|| refused("no_such_animation", format!("There is no animation a{}.", id.0)))
}

fn timeline_of_slice(draft: &Project, slice: SliceId) -> Result<TimelineId, Refused> {
    draft
        .timeline_with_slice(slice)
        .map(|t| t.id)
        .ok_or_else(|| slices::no_slice(slice))
}

// ---- Finding the right timeline ----

type Outcome = Result<(), Refused>;

fn edit(
    draft: &mut Project,
    library: &Library,
    by: By,
    id: TimelineId,
    change: impl FnOnce(&mut Edit) -> Outcome,
) -> Result<Made, Refused> {
    let Project {
        media,
        timelines,
        next_id,
        figures,
        ..
    } = draft;
    let t = timelines
        .iter_mut()
        .find(|t| t.id == id)
        .ok_or_else(|| no_timeline(id))?;
    let mut e = Edit {
        t: Arc::make_mut(t),
        media,
        figures,
        library,
        next_id,
        by,
        made: Made::default(),
    };
    change(&mut e)?;
    e.settle_slices()?;
    e.settle_inside();
    e.settle_animations();
    Ok(e.made)
}

/// All the clips must be on one timeline.
fn edit_clips(
    draft: &mut Project,
    library: &Library,
    by: By,
    clips: &[ClipId],
    change: impl FnOnce(&mut Edit) -> Outcome,
) -> Result<Made, Refused> {
    let first = *clips
        .first()
        .ok_or_else(|| refused("nothing_chosen", "No clip was chosen."))?;
    let id = draft
        .timeline_with_clip(first)
        .ok_or_else(|| no_clip(first))?
        .id;
    edit(draft, library, by, id, change)
}

fn edit_items(
    draft: &mut Project,
    library: &Library,
    by: By,
    items: &[ItemId],
    change: impl FnOnce(&mut Edit) -> Outcome,
) -> Result<Made, Refused> {
    let first = *items
        .first()
        .ok_or_else(|| refused("nothing_chosen", "Nothing was chosen."))?;
    let id = draft
        .timeline_with_item(first)
        .ok_or_else(|| no_item(first))?
        .id;
    edit(draft, library, by, id, change)
}

// ---- Small help ----

fn new_id(next_id: &mut u32) -> u32 {
    let id = *next_id;
    *next_id += 1;
    id
}

fn media_mut(draft: &mut Project, id: MediaId) -> Result<&mut Media, Refused> {
    let found = draft
        .media
        .iter_mut()
        .find(|m| m.id == id)
        .map(Arc::make_mut);
    found.ok_or_else(|| no_media(id))
}

fn fix_words(media: &mut Media, first: WordKey, last: WordKey, text: Option<&str>) {
    media
        .word_fixes
        .retain(|f| f.last < first || f.first > last);
    if let Some(text) = text {
        media.word_fixes.push(WordFix {
            first,
            last,
            text: text.trim().to_string(),
        });
        media.word_fixes.sort_by_key(|f| f.first);
    }
}

fn change_timeline(t: &mut Timeline, to: &TimelineChange) {
    if let Some(shape) = to.shape {
        t.shape = shape;
        t.shape_chosen = true;
    }
    t.fit = to.fit.unwrap_or(t.fit);
    t.volume = to.volume.unwrap_or(t.volume).min(200);
    t.even_loudness = to.even_loudness.unwrap_or(t.even_loudness);
    if let Some(captions) = &to.captions {
        t.captions = CaptionStyle {
            words: captions.words.clamp(1, 7),
            size_percent: captions.size_percent.clamp(40, 250),
            ..captions.clone()
        };
    }
}

fn add_timeline(draft: &mut Project, t: Timeline) -> Made {
    let id = t.id;
    draft.timelines.push(Arc::new(t));
    Made {
        timelines: vec![id],
        ..Made::default()
    }
}

/// Give a copied timeline its own names, and point its items at the new clips.
fn rename_contents(t: &mut Timeline, next_id: &mut u32) {
    let mut renamed = HashMap::new();
    for clip in &mut t.main {
        let id = ClipId(new_id(next_id));
        renamed.insert(clip.id, id);
        clip.id = id;
    }
    // The copy has slices of its own, with new names, so that a name tells which edit it is in.
    let mut slices = HashMap::new();
    for slice in &mut t.slices {
        let id = SliceId(new_id(next_id));
        slices.insert(slice.id, id);
        slice.id = id;
    }
    for clip in &mut t.main {
        clip.slice = clip.slice.and_then(|s| slices.get(&s).copied());
    }
    let mut items_renamed = HashMap::new();
    for item in &mut t.items {
        let old = item.id;
        item.id = ItemId(new_id(next_id));
        items_renamed.insert(old, item.id);
        point_at(&mut item.start, &renamed);
        if let End::At(anchor) = &mut item.end {
            point_at(anchor, &renamed);
        }
    }
    // Animations follow what they animate to its new name, and keep their keys on the new clips.
    t.animations.retain_mut(|a| {
        a.target = match a.target {
            Target::Item(i) => match items_renamed.get(&i) {
                Some(n) => Target::Item(*n),
                None => return false,
            },
            Target::Clip(c) => match renamed.get(&c) {
                Some(n) => Target::Clip(*n),
                None => return false,
            },
        };
        a.id = AnimationId(new_id(next_id));
        a.keys.iter_mut().for_each(|k| point_at(&mut k.at, &renamed));
        a.braces.retain_mut(|b| match items_renamed.get(&b.item) {
            Some(n) => {
                b.item = *n;
                true
            }
            None => false,
        });
        true
    });
    // Things inside a split follow the split to its new name.
    for item in &mut t.items {
        if let Some((split, n)) = item.inside {
            item.inside = items_renamed.get(&split).map(|s| (*s, n));
        }
    }
}

fn point_at(anchor: &mut Anchor, renamed: &HashMap<ClipId, ClipId>) {
    if let Anchor::Moment { clip, .. } = anchor {
        *clip = renamed.get(clip).copied().unwrap_or(*clip);
    }
}

fn remove_media(draft: &mut Project, id: MediaId, with_clips: bool) -> Result<Made, Refused> {
    let name = media_mut(draft, id)?.name.clone();
    let clips = |t: &Timeline| {
        t.main
            .iter()
            .filter(|c| c.is_live() && c.media() == Some(id))
            .count()
    };
    let items = |t: &Timeline| {
        t.items
            .iter()
            .filter(|i| i.what.media() == Some(id))
            .count()
    };
    let raw = |t: &Timeline| t.raw.iter().filter(|p| p.media == id).count();
    let used: usize = draft
        .timelines
        .iter()
        .map(|t| clips(t) + items(t) + raw(t))
        .sum();
    if used > 0 && !with_clips {
        return Err(refused(
            "in_use",
            format!("{name} is used {used} times. Remove it and those clips?"),
        ));
    }
    for t in &mut draft.timelines {
        if t.main.iter().any(|c| c.media() == Some(id)) || items(t) + raw(t) > 0 {
            let t = Arc::make_mut(t);
            t.main.retain(|c| c.media() != Some(id));
            t.raw.retain(|p| p.media != id);
            t.items.retain(|i| i.what.media() != Some(id));
            drop_lost_items(t);
            creative::settle_inside(t);
            creative::settle_animations_of(t);
        }
    }
    draft.media.retain(|m| m.id != id);
    Ok(Made::default())
}

/// Items tied to a clip that is gone for good go with it.
fn drop_lost_items(t: &mut Timeline) {
    let there: std::collections::HashSet<ClipId> = t.main.iter().map(|c| c.id).collect();
    let lost = |a: &Anchor| matches!(a, Anchor::Moment { clip, .. } if !there.contains(clip));
    t.items
        .retain(|i| !lost(&i.start) && !matches!(&i.end, End::At(a) if lost(a)));
}

fn name_from(text: &str) -> Result<String, Refused> {
    match text.trim() {
        "" => Err(refused("no_name", "Give it a name.")),
        name => Ok(name.chars().take(120).collect()),
    }
}

fn no_media(id: MediaId) -> Refused {
    refused("no_such_media", format!("There is no file m{}.", id.0))
}

fn no_timeline(id: TimelineId) -> Refused {
    refused("no_such_timeline", format!("There is no edit t{}.", id.0))
}

fn no_clip(id: ClipId) -> Refused {
    refused(
        "no_such_clip",
        format!(
            "There is no clip c{}. It may have been joined to its neighbour, or undone.",
            id.0
        ),
    )
}

fn no_item(id: ItemId) -> Refused {
    refused(
        "no_such_item",
        format!("There is nothing called i{}.", id.0),
    )
}
