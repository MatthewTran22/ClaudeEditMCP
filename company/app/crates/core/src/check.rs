//! Looks over a finished edit for things that will feel wrong. Used by Review, Export and Claude.

use serde::{Deserialize, Serialize};

use crate::layout::{Layout, runs_on};
use crate::library::Library;
use crate::project::*;
use crate::time::Frames;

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
}

/// Joins closer together than this, three in a row, feel choppy. A starting guess from DESIGN.md.
const CLOSE: f64 = 4.5;
const SHORTEST_TEXT: f64 = 1.5;

pub fn check(project: &Project, library: &Library, t: &Timeline, layout: &Layout) -> Vec<Warning> {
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
            found.extend(choppy(&run));
            run.clear();
        }
        run.push((pair[1].from, pair[1].id));
    }
    found.extend(choppy(&run));

    for placed in &layout.items {
        let item = &t.items[placed.index];
        if matches!(item.what, What::Text { .. })
            && (placed.to - placed.from).seconds(t.rate) < SHORTEST_TEXT
        {
            let message = "This text is gone before it can be read.".to_string();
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
    found.extend(joins(project, library, t, layout));
    found.extend(soft(project, t, layout));
    found.extend(overlaps(project, library, t, layout));
    found.sort_by_key(|w| (w.at, w.to));
    found
}

fn choppy(run: &[(Frames, ClipId)]) -> Option<Warning> {
    let (first, last) = (run.first()?, run.last()?);
    let message = format!("{} cuts close together. May feel choppy.", run.len());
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

fn joins(project: &Project, library: &Library, t: &Timeline, layout: &Layout) -> Vec<Warning> {
    let mut found = Vec::new();
    for pair in layout.clips.windows(2) {
        let (a, b) = (&t.main[pair[0].index], &t.main[pair[1].index]);
        if runs_on(a, b, t.rate) {
            continue;
        }
        let join = pair[1].from;
        let warn = |kind, message: &str| Warning {
            at: join,
            to: join,
            kind,
            message: message.to_string(),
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

fn soft(project: &Project, t: &Timeline, layout: &Layout) -> Vec<Warning> {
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
                message: message(limit),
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
                "{} Together with the clip's own zoom it is {total:.1}x.",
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

// ---- Things on top of each other ----

/// Two of the same thing at the same time and place on one lane, and sounds that hide talking.
fn overlaps(project: &Project, library: &Library, t: &Timeline, layout: &Layout) -> Vec<Warning> {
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
                message: message.into(),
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
            message: message.into(),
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
