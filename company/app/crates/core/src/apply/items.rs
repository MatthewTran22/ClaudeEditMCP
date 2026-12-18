//! Edits of everything that is not the main lane, and copy and paste for both.

use super::*;
use crate::layout::lay_out;
use crate::time::Frames;

impl Edit<'_> {
    fn check_item(&self, item: &Item) -> Outcome {
        self.check_creative(item)?;
        if !item.what.fits(item.lane) {
            return Err(refused(
                "wrong_lane",
                format!("That does not go on the {:?} lane.", item.lane),
            ));
        }
        if let Some(id) = item.what.media() {
            let media = self
                .media
                .iter()
                .find(|m| m.id == id)
                .ok_or_else(|| no_media(id))?;
            let can = if matches!(item.what, What::Sound { .. }) {
                media.kind.has_sound()
            } else {
                media.kind.size().is_some()
            };
            if !can {
                return Err(refused(
                    "wrong_kind",
                    format!("{} cannot be used there.", media.name),
                ));
            }
        }
        let mut anchors = vec![&item.start];
        match &item.end {
            End::After(length) if *length < Frames(1) => {
                return Err(refused("too_short", "It needs a length."));
            }
            End::After(_) => {}
            End::At(anchor) => anchors.push(anchor),
        }
        for anchor in anchors {
            if let Anchor::Moment { clip, .. } = anchor
                && self.t.clip(*clip).is_none()
            {
                return Err(no_clip(*clip));
            }
        }
        Ok(())
    }

    pub(super) fn add_item(&mut self, item: &Item) -> Outcome {
        self.check_item(item)?;
        let id = ItemId(new_id(self.next_id));
        self.t.items.push(Item {
            id,
            by_hand: Vec::new(),
            ..item.clone()
        });
        self.made.items.push(id);
        Ok(())
    }

    pub(super) fn change_item(&mut self, item: &Item) -> Outcome {
        self.check_item(item)?;
        let place = self
            .t
            .items
            .iter()
            .position(|i| i.id == item.id)
            .ok_or_else(|| no_item(item.id))?;
        let old = &self.t.items[place];
        let changed = changed_parts(old, item);
        if self.by.must_respect_the_person() && changed.iter().any(|p| old.by_hand.contains(p)) {
            self.made
                .left_alone
                .push(format!("i{}: set by the person", item.id.0));
            return Ok(());
        }
        let mut by_hand = old.by_hand.clone();
        if self.by.author == Author::Person {
            by_hand.extend(changed.into_iter().filter(|p| !old.by_hand.contains(p)));
        }
        self.t.items[place] = Item {
            by_hand,
            ..item.clone()
        };
        Ok(())
    }

    /// Takes one thing off the lane, whoever set it (an undo brings it back). A split lets go of what was inside it.
    pub(super) fn drop_item(&mut self, id: ItemId) {
        if let Some(Item {
            what: What::Split { cells, .. },
            ..
        }) = self.t.item(id)
        {
            let cells = cells.clone();
            let freed = super::creative::free_inside_of(self.t, id, &cells);
            if freed > 0 {
                self.made.notes.push(format!(
                    "{freed} things that were inside the split went back to the full frame"
                ));
            }
        }
        self.t.items.retain(|i| i.id != id);
    }

    pub(super) fn remove_items(&mut self, items: &[ItemId]) -> Outcome {
        for id in items {
            let item = self.t.item(*id).ok_or_else(|| no_item(*id))?;
            if self.by.must_respect_the_person() && !item.by_hand.is_empty() {
                self.made
                    .left_alone
                    .push(format!("i{}: set by the person", id.0));
                continue;
            }
            self.drop_item(*id);
        }
        Ok(())
    }

    pub(super) fn detach_sound(&mut self, id: ClipId) -> Outcome {
        let rate = self.t.rate;
        let clip = self
            .t
            .main
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| no_clip(id))?;
        let Source::Media(media) = clip.source else {
            return Err(refused("no_sound", "This clip has no sound."));
        };
        if clip.speed_percent != 100 {
            return Err(refused(
                "speed_changed",
                "Set the speed back to 1x before detaching the sound.",
            ));
        }
        let item = Item {
            id: ItemId(0),
            lane: LaneKind::Music,
            row: 0,
            start: Anchor::Moment {
                clip: id,
                at: clip.start,
            },
            end: End::At(Anchor::Moment {
                clip: id,
                at: clip.end(rate),
            }),
            what: What::Sound {
                media,
                from: clip.start,
                volume: clip.volume,
                fade_in: clip.fade_in,
                fade_out: clip.fade_out,
                talk_percent: 100,
                under_talk_percent: 100,
            },
            by_hand: Vec::new(),
            inside: None,
        };
        clip.muted = true;
        self.add_item(&item)
    }

    pub(super) fn paste(&mut self, at: Frames, what: &Clipping) -> Outcome {
        let mut renamed = HashMap::new();
        if !what.clips.is_empty() {
            let first = self.index_at_frame(at);
            for (offset, clip) in what.clips.iter().enumerate() {
                let id = ClipId(new_id(self.next_id));
                renamed.insert(clip.id, id);
                self.made.clips.push(id);
                self.t.main.insert(
                    first + offset,
                    Clip {
                        id,
                        by_hand: Vec::new(),
                        kept: Vec::new(),
                        ..clip.clone()
                    },
                );
            }
            self.hand_on_pasted(first, what.clips.len());
        }
        let layout = lay_out(self.t);
        let mut item_names: HashMap<ItemId, ItemId> = HashMap::new();
        for copied in &what.items {
            let mut item = copied.item.clone();
            if item.inside.is_some_and(|(s, _)| self.t.item(s).is_none()) {
                item.inside = None;
            }
            let known =
                |a: &Anchor| matches!(a, Anchor::Moment { clip, .. } if renamed.contains_key(clip));
            if known(&item.start) {
                point_at(&mut item.start, &renamed);
            } else {
                item.start = layout.anchor_at(self.t, at + copied.after, item.lane);
            }
            match &mut item.end {
                End::At(anchor) if known(anchor) => point_at(anchor, &renamed),
                end => *end = End::After(copied.length),
            }
            self.add_item(&item)?;
            if let Some(new) = self.made.items.last() {
                item_names.insert(copied.item.id, *new);
            }
        }
        // A pasted thing sits in the pasted split, when that was copied with it.
        for new in item_names.values() {
            if let Some(item) = self.t.items.iter_mut().find(|i| i.id == *new)
                && let Some((split, n)) = item.inside
                && let Some(copy) = item_names.get(&split)
            {
                item.inside = Some((*copy, n));
            }
        }
        Ok(())
    }
}

/// Pick things up for Paste. Things lying on a copied clip come along with it.
pub fn copy(t: &Timeline, clips: &[ClipId], items: &[ItemId]) -> Clipping {
    let layout = lay_out(t);
    let chosen: Vec<_> = layout
        .clips
        .iter()
        .filter(|p| clips.contains(&p.id))
        .collect();
    let on_chosen =
        |i: &Item| matches!(i.start, Anchor::Moment { clip, .. } if clips.contains(&clip));
    let things: Vec<_> = layout
        .items
        .iter()
        .filter(|p| items.contains(&p.id) || on_chosen(&t.items[p.index]))
        .collect();
    let first = chosen
        .iter()
        .map(|c| c.from)
        .chain(things.iter().map(|i| i.from))
        .min()
        .unwrap_or(Frames::ZERO);
    Clipping {
        clips: chosen.iter().map(|p| t.main[p.index].clone()).collect(),
        items: things
            .iter()
            .map(|p| CopiedItem {
                after: p.from - first,
                length: p.to - p.from,
                item: t.items[p.index].clone(),
            })
            .collect(),
    }
}

fn changed_parts(old: &Item, new: &Item) -> Vec<Part> {
    let mut parts = Vec::new();
    if old.start != new.start {
        parts.push(Part::Start);
    }
    if old.end != new.end {
        parts.push(Part::End);
    }
    if old.lane != new.lane || old.row != new.row {
        parts.push(Part::Order);
    }
    match (&old.what, &new.what) {
        (a, b) if a == b => {}
        (What::Sound { .. }, _) => parts.push(Part::Sound),
        (What::Text { text: a, .. }, What::Text { text: b, .. }) if a != b => {
            parts.push(Part::Text)
        }
        _ => parts.push(Part::Look),
    }
    parts
}
