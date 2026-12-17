//! Slices (SLICES.md): the commands for them, keeping the clips of one slice together, and "Good means
//! hands off" for Claude.

use super::*;
use crate::time::{Frames, TICKS_PER_SECOND};

impl Edit<'_> {
    fn slice_index(&self, id: SliceId) -> Result<usize, Refused> {
        self.t
            .slices
            .iter()
            .position(|s| s.id == id)
            .ok_or_else(|| no_slice(id))
    }

    /// Where the clips of a slice are on Main, first and last. Cut pieces count: they carry its id too.
    fn run_of(&self, id: SliceId) -> Option<(usize, usize)> {
        let mut places = (0..self.t.main.len()).filter(|i| self.t.main[*i].slice == Some(id));
        let first = places.next()?;
        Some((first, places.next_back().unwrap_or(first)))
    }

    fn has_live_footage(&self, id: SliceId) -> bool {
        self.t
            .main
            .iter()
            .any(|c| c.slice == Some(id) && c.is_live() && c.source != Source::Gap)
    }

    pub(super) fn add_slices(&mut self, slices: &[Slice]) -> Outcome {
        if slices.is_empty() {
            return Err(refused("nothing_chosen", "There is nothing to add."));
        }
        for slice in slices {
            if !matches!(slice.state, SliceState::Idea | SliceState::Kept) {
                return Err(refused(
                    "bad_state",
                    "A new slice starts as an idea or as kept. It becomes a draft when footage is put in it.",
                ));
            }
            let id = SliceId(new_id(self.next_id));
            self.t.slices.push(Slice {
                id,
                name: name_from(&slice.name)?,
                why: one_line(&slice.why),
                source: slice.source,
                state: slice.state,
                by_hand: Vec::new(),
            });
            self.made.slices.push(id);
        }
        Ok(())
    }

    pub(super) fn change_slice(&mut self, id: SliceId, to: &SliceChange) -> Outcome {
        let i = self.slice_index(id)?;
        let old = self.t.slices[i].clone();
        // The one thing Claude may do to a good slice: open it again. The rest is checked in `guard`.
        let leaves = |state: &SliceState| !matches!(state, SliceState::Good | SliceState::Draft);
        if self.by.author == Author::Claude
            && old.state == SliceState::Good
            && to.state.as_ref().is_some_and(leaves)
        {
            return Err(good_hands_off(&old));
        }
        let text_by_hand = old.by_hand.contains(&Part::Text);
        let wants_text = to.name.is_some() || to.why.is_some();
        if self.by.must_respect_the_person() && text_by_hand && wants_text {
            self.made.left_alone.push(format!(
                "s{}: the name and why were set by the person",
                id.0
            ));
        } else if wants_text {
            let slice = &mut self.t.slices[i];
            if let Some(name) = &to.name {
                slice.name = name_from(name)?;
            }
            if let Some(why) = &to.why {
                slice.why = one_line(why);
            }
            if self.by.author == Author::Person && !slice.by_hand.contains(&Part::Text) {
                slice.by_hand.push(Part::Text);
            }
        }
        if let Some(state) = to.state {
            self.set_state(i, state)?;
        }
        Ok(())
    }

    fn set_state(&mut self, i: usize, wanted: SliceState) -> Outcome {
        let id = self.t.slices[i].id;
        let old = self.t.slices[i].state;
        if wanted == old {
            return Ok(());
        }
        if wanted == SliceState::Dropped {
            // Like any cut: the clips stay in the list, switched off, and can come back.
            for k in 0..self.t.main.len() {
                if self.t.main[k].slice == Some(id) && self.t.main[k].is_live() {
                    self.t.main[k].cut = self.cut_note(DROPPED_WITH_SLICE, true);
                    self.made.clips.push(self.t.main[k].id);
                }
            }
            self.t.slices[i].state = wanted;
            return Ok(());
        }
        if old == SliceState::Dropped {
            for k in 0..self.t.main.len() {
                let clip = &mut self.t.main[k];
                let ours = clip
                    .cut
                    .as_ref()
                    .is_some_and(|n| n.why == DROPPED_WITH_SLICE);
                if clip.slice == Some(id) && ours {
                    clip.cut = None;
                    self.made.clips.push(clip.id);
                }
            }
        }
        let has_footage = self.has_live_footage(id);
        let state = match wanted {
            SliceState::Good if !has_footage => {
                return Err(refused(
                    "nothing_to_approve",
                    format!(
                        "s{} has no footage yet, so there is nothing to call good.",
                        id.0
                    ),
                ));
            }
            // Footage cannot be taken out of a slice by changing its word.
            SliceState::Idea | SliceState::Kept | SliceState::Draft if has_footage => {
                SliceState::Draft
            }
            SliceState::Draft => {
                self.made
                    .notes
                    .push(format!("s{} has no footage yet, so it is only kept.", id.0));
                SliceState::Kept
            }
            other => other,
        };
        self.t.slices[i].state = state;
        Ok(())
    }

    /// Moves its place in the list, and its clips on Main with it.
    pub(super) fn move_slice(&mut self, id: SliceId, after: Option<SliceId>) -> Outcome {
        let i = self.slice_index(id)?;
        if after == Some(id) {
            return Err(refused("cannot_move", "A slice cannot go after itself."));
        }
        if let Some(a) = after {
            self.slice_index(a)?;
        }
        if self.by.must_respect_the_person() && self.t.slices[i].by_hand.contains(&Part::Order) {
            self.made
                .left_alone
                .push(format!("s{}: its place was set by the person", id.0));
            return Ok(());
        }
        let mut slice = self.t.slices.remove(i);
        if self.by.author == Author::Person && !slice.by_hand.contains(&Part::Order) {
            slice.by_hand.push(Part::Order);
        }
        let place = after.map_or(0, |a| {
            self.t
                .slices
                .iter()
                .position(|s| s.id == a)
                .map_or(0, |p| p + 1)
        });
        self.t.slices.insert(place, slice);
        let clips: Vec<Clip> = {
            let mut taken = Vec::new();
            let mut k = 0;
            while k < self.t.main.len() {
                if self.t.main[k].slice == Some(id) {
                    taken.push(self.t.main.remove(k));
                } else {
                    k += 1;
                }
            }
            taken
        };
        let at = self.index_for_slice(id);
        self.t.main.splice(at..at, clips);
        Ok(())
    }

    /// Where the clips of a slice go so that Main follows the list: after the last clip of the nearest
    /// slice before it that has clips, else before the first clip of the nearest one after it, else at the
    /// end. Clips in no slice, from before there were slices, stay in front.
    fn index_for_slice(&self, id: SliceId) -> usize {
        let Some(place) = self.t.slices.iter().position(|s| s.id == id) else {
            return self.t.main.len();
        };
        let before = self.t.slices[..place]
            .iter()
            .rev()
            .find_map(|s| self.run_of(s.id));
        let after = self.t.slices[place + 1..]
            .iter()
            .find_map(|s| self.run_of(s.id));
        match (before, after) {
            (Some((_, last)), _) => last + 1,
            (None, Some((first, _))) => first,
            (None, None) => self.t.main.len(),
        }
    }

    /// Footage for a slice. See `Command::Insert`.
    pub(super) fn insert_in_slice(
        &mut self,
        slice: SliceId,
        pieces: &[NewPiece],
        at: InsertAt,
    ) -> Outcome {
        let i = self.slice_index(slice)?;
        if self.t.slices[i].state == SliceState::Dropped {
            return Err(refused(
                "dropped",
                format!(
                    "s{} is dropped. Keep it again before putting footage in it.",
                    slice.0
                ),
            ));
        }
        let place = match self.run_of(slice) {
            None => self.index_for_slice(slice),
            Some((first, last)) => {
                let place = match at {
                    InsertAt::Start => first,
                    InsertAt::End => last + 1,
                    InsertAt::After(id) => self.with_cut_pieces(self.index(id)?).1,
                    InsertAt::Frame(frame) => self.index_at_frame(frame),
                };
                // After a split the run may have moved on by one.
                let (first, last) = self.run_of(slice).unwrap_or((first, last));
                if place < first || place > last + 1 {
                    return Err(refused(
                        "not_next_to_slice",
                        format!("Footage for s{} must go next to its other clips.", slice.0),
                    ));
                }
                place
            }
        };
        self.put_in(pieces, place, Some(slice))?;
        let state = &mut self.t.slices[i].state;
        if matches!(*state, SliceState::Idea | SliceState::Kept) {
            *state = SliceState::Draft;
        }
        Ok(())
    }

    /// A clip put in the middle of a slice joins it, so that the slice stays in one piece.
    pub(super) fn join_surrounding(&mut self, first: usize, count: usize) {
        let main = &mut self.t.main;
        let Some(around) = first.checked_sub(1).and_then(|b| {
            let (before, after) = (main[b].slice, main.get(first + count)?.slice);
            before.filter(|s| Some(*s) == after)
        }) else {
            return;
        };
        for clip in &mut main[first..first + count] {
            clip.slice = Some(around);
        }
    }

    /// Pasted clips keep their slice only where it is: when they land in it or right next to it.
    pub(super) fn hand_on_pasted(&mut self, first: usize, count: usize) {
        let here = |t: &Timeline, s: Option<SliceId>| s.filter(|s| t.slice(*s).is_some());
        for k in first..first + count {
            self.t.main[k].slice = here(self.t, self.t.main[k].slice);
        }
        let near = |main: &[Clip], k: usize, wanted: Option<SliceId>| {
            (k > 0 && main[k - 1].slice == wanted)
                || main.get(k + 1).is_some_and(|c| c.slice == wanted)
        };
        let wanted: Vec<Option<SliceId>> = (first..first + count)
            .map(|k| self.t.main[k].slice)
            .collect();
        // Next to a neighbour that is itself pasted and loses its slice counts for nothing.
        for (n, k) in (first..first + count).enumerate() {
            let keep = {
                let main = &self.t.main;
                wanted[n].is_some() && near(main, k, wanted[n])
            };
            if !keep {
                self.t.main[k].slice = None;
            }
        }
        for (n, k) in (first..first + count).enumerate().rev() {
            if self.t.main[k].slice.is_none()
                && wanted[n].is_some()
                && near(&self.t.main, k, wanted[n])
            {
                self.t.main[k].slice = wanted[n];
            }
        }
        self.join_surrounding(first, count);
    }

    /// After any edit: the clips of a slice are still together, and the list of slices is in the order
    /// of Main.
    pub(super) fn settle_slices(&mut self) -> Outcome {
        if self.t.slices.is_empty() {
            return Ok(());
        }
        for slice in &self.t.slices {
            let Some((first, last)) = self.run_of(slice.id) else {
                continue;
            };
            if slice.state == SliceState::Dropped
                && self.t.main[first..=last].iter().any(Clip::is_live)
            {
                return Err(refused(
                    "dropped",
                    format!(
                        "{} is dropped, so nothing can be put in it. Keep it again first.",
                        label(slice)
                    ),
                ));
            }
            if self.t.main[first..=last]
                .iter()
                .any(|c| c.slice != Some(slice.id))
            {
                return Err(refused(
                    "splits_slice",
                    format!(
                        "That would put something in the middle of {}. Put it before or after the slice, or in the slice.",
                        label(slice)
                    ),
                ));
            }
        }
        // Slices with clips take the places of slices with clips, in the order of Main.
        let mut with_clips: Vec<(usize, SliceId)> = self
            .t
            .slices
            .iter()
            .filter_map(|s| self.run_of(s.id).map(|(first, _)| (first, s.id)))
            .collect();
        with_clips.sort();
        let mut next = with_clips.into_iter().map(|(_, id)| id);
        let order: Vec<SliceId> = self
            .t
            .slices
            .iter()
            .map(|s| {
                if self.run_of(s.id).is_some() {
                    next.next().unwrap_or(s.id)
                } else {
                    s.id
                }
            })
            .collect();
        let mut old = std::mem::take(&mut self.t.slices);
        for id in order {
            if let Some(p) = old.iter().position(|s| s.id == id) {
                self.t.slices.push(old.remove(p));
            }
        }
        Ok(())
    }
}

// ---- Good means hands off ----

/// What Claude may not change in a good slice, as it is. Where the slice sits in the list and on Main
/// is not part of it, and neither are fades and early sound on its first and last clip: joins need
/// those.
#[derive(PartialEq)]
struct Frozen {
    slice: Slice,
    clips: Vec<Clip>,
    items: Vec<Item>,
    fixes: Vec<(MediaId, WordFix)>,
}

fn frozen(project: &Project, t: &Timeline, id: SliceId) -> Option<Frozen> {
    let slice = t.slice(id)?.clone();
    let mut clips: Vec<Clip> = t
        .main
        .iter()
        .filter(|c| c.slice == Some(id))
        .cloned()
        .collect();
    let live: Vec<usize> = (0..clips.len()).filter(|k| clips[*k].is_live()).collect();
    for k in [live.first(), live.last()].into_iter().flatten() {
        clips[*k].fade_in = Frames::ZERO;
        clips[*k].fade_out = Frames::ZERO;
        clips[*k].sound_early = Frames::ZERO;
    }
    let tied = |a: &Anchor| matches!(a, Anchor::Moment { clip, .. } if clips.iter().any(|c| c.id == *clip));
    let items = t
        .items
        .iter()
        .filter(|i| tied(&i.start) || matches!(&i.end, End::At(a) if tied(a)))
        .cloned()
        .collect();
    // A fixed word changes the captions of every clip that shows it.
    let mut fixes = Vec::new();
    for clip in &clips {
        let (Some(media), Source::Media(_)) =
            (clip.media().and_then(|m| project.media(m)), &clip.source)
        else {
            continue;
        };
        let hundredth = TICKS_PER_SECOND / 100;
        let (from, to) = (clip.start.0, clip.end(t.rate).0);
        for fix in &media.word_fixes {
            let (a, b) = (
                fix.first.0 as i64 * hundredth,
                fix.last.0 as i64 * hundredth,
            );
            let entry = (media.id, fix.clone());
            if a < to && b >= from && !fixes.contains(&entry) {
                fixes.push(entry);
            }
        }
    }
    Some(Frozen {
        slice,
        clips,
        items,
        fixes,
    })
}

/// The good slices of a project, as they are now. Taken before a command by Claude.
pub(super) struct Hands {
    good: Vec<(TimelineId, SliceId, Frozen)>,
}

pub(super) fn before(draft: &Project, by: By) -> Option<Hands> {
    if by.author != Author::Claude {
        return None;
    }
    let mut good = Vec::new();
    for t in &draft.timelines {
        for s in t.slices.iter().filter(|s| s.state == SliceState::Good) {
            good.extend(frozen(draft, t, s.id).map(|f| (t.id, s.id, f)));
        }
    }
    (!good.is_empty()).then_some(Hands { good })
}

/// Refuses if the command changed a good slice, its clips or the things on them. Opening one again is
/// the way to change it, and that is checked in `change_slice`.
pub(super) fn guard(hands: Hands, now: &Project, command: &Command) -> Outcome {
    let opening = match command {
        Command::ChangeSlice { slice, .. } => Some(*slice),
        _ => None,
    };
    for (timeline, id, mut was) in hands.good {
        let is = now.timeline(timeline).and_then(|t| frozen(now, t, id));
        let untouched = is.is_some_and(|mut is| {
            if opening == Some(id) {
                // Only its state may differ.
                is.slice.state = was.slice.state;
            }
            is == was
        });
        if !untouched {
            was.slice.state = SliceState::Good;
            return Err(good_hands_off(&was.slice));
        }
    }
    Ok(())
}

/// How a slice is named to people: its id and name.
pub(super) fn label(slice: &Slice) -> String {
    format!("\"{}\" (s{})", slice.name, slice.id.0)
}

pub(super) fn good_hands_off(slice: &Slice) -> Refused {
    refused(
        "slice_is_good",
        format!(
            "{} is good, so it was left as it is. If the person asked for a change in chat, open it again first (open_again \"s{}\"), then change it.",
            label(slice),
            slice.id.0
        ),
    )
}

pub(super) fn no_slice(id: SliceId) -> Refused {
    refused("no_such_slice", format!("There is no slice s{}.", id.0))
}

/// One line of at most `Slice::LONGEST_WHY` characters.
fn one_line(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(Slice::LONGEST_WHY).collect()
}
