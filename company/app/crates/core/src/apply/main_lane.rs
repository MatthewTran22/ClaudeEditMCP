//! Edits of the main lane. Cut pieces stay in the list, switched off, so every cut can come back in
//! the right place, and the same footage can be used any number of times.

use super::*;
use crate::layout::{lay_out, runs_on};
use crate::library::Span;
use crate::pauses;
use crate::time::{Frames, Rate, Ticks};

const BEGINNING: Ticks = Ticks(i64::MIN);
const END: Ticks = Ticks(i64::MAX);

impl Edit<'_> {
    pub(super) fn index(&self, id: ClipId) -> Result<usize, Refused> {
        self.t
            .main
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| no_clip(id))
    }

    /// True when Claude must not touch this, because the person set it. The answer says so.
    fn is_left_alone(&mut self, i: usize, part: Part) -> bool {
        let clip = &self.t.main[i];
        let alone = self.by.must_respect_the_person() && clip.by_hand.contains(&part);
        if alone {
            self.made
                .left_alone
                .push(format!("c{}: {part:?} was set by the person", clip.id.0));
        }
        alone
    }

    fn remember_by_hand(&mut self, i: usize, part: Part) {
        let clip = &mut self.t.main[i];
        if self.by.author == Author::Person && !clip.by_hand.contains(&part) {
            clip.by_hand.push(part);
        }
    }

    pub(super) fn cut_note(&self, why: &str, whole: bool) -> Option<CutNote> {
        Some(CutNote {
            by: self.by.author,
            why: why.to_string(),
            whole,
        })
    }

    /// A gap belongs to the slice of what it stands in for, so that the slice stays in one piece.
    fn new_gap(&mut self, length: Frames, slice: Option<SliceId>) -> Clip {
        Clip {
            slice,
            ..Clip::new(
                ClipId(new_id(self.next_id)),
                Source::Gap,
                Ticks::ZERO,
                length,
            )
        }
    }

    /// How long the file behind a clip is. None for stills and gaps, which can be any length.
    fn footage_length(&self, source: &Source) -> Option<Ticks> {
        match source {
            Source::Media(id) => self
                .media
                .iter()
                .find(|m| m.id == *id)
                .and_then(|m| m.kind.length()),
            _ => None,
        }
    }

    /// Make two pieces of one. Things on it go to the half that holds their moment.
    fn split_piece(&mut self, i: usize, offset: Frames) {
        let rate = self.t.rate;
        let first = &mut self.t.main[i];
        let mut second = first.clone();
        second.id = ClipId(new_id(self.next_id));
        second.start = first.footage_at(offset, rate);
        second.length = first.length - offset;
        second.fade_in = Frames::ZERO;
        second.sound_early = Frames::ZERO;
        second.fade_out = second.fade_out.min(second.length);
        first.length = offset;
        first.fade_out = Frames::ZERO;
        first.fade_in = first.fade_in.min(offset);
        let (a, b, boundary) = (first.id, second.id, second.start);
        self.t.main.insert(i + 1, second);
        rehome(
            &mut self.t.items,
            &mut self.t.animations,
            &[a],
            &[(a, BEGINNING, boundary), (b, boundary, END)],
        );
    }

    pub(super) fn split(&mut self, id: ClipId, at: Ticks) -> Outcome {
        let i = self.index(id)?;
        let clip = &self.t.main[i];
        let offset = clip.offset_of(at, self.t.rate);
        if !clip.is_live() || offset < Frames(1) || offset > clip.length - Frames(1) {
            return Err(refused("too_close", "Too close to the edge to split."));
        }
        self.split_piece(i, offset);
        self.made.clips.push(self.t.main[i + 1].id);
        Ok(())
    }

    pub(super) fn cut(&mut self, id: ClipId, spans: &[Span], why: &str) -> Outcome {
        let i = self.index(id)?;
        let rate = self.t.rate;
        let clip = self.t.main[i].clone();
        if !clip.is_live() {
            return Err(refused("already_cut", format!("c{} is already cut.", id.0)));
        }
        let mut ranges: Vec<(Frames, Frames)> = Vec::new();
        for span in spans {
            let overlaps = |k: &Span| k.from < span.to && k.to > span.from;
            if self.by.must_respect_the_person() && clip.kept.iter().any(overlaps) {
                self.made
                    .left_alone
                    .push(format!("c{}: the person brought this footage back", id.0));
                continue;
            }
            let inside = |t: Ticks| clip.offset_of(t, rate).clamp(Frames::ZERO, clip.length);
            let (from, to) = (inside(span.from), inside(span.to));
            if to > from {
                ranges.push((from, to));
            }
        }
        if ranges.is_empty() {
            let refuse = self.made.left_alone.is_empty();
            return if refuse {
                Err(refused("nothing_to_cut", "None of that is in this clip."))
            } else {
                Ok(())
            };
        }
        ranges.sort();
        let mut joined: Vec<(Frames, Frames)> = Vec::new();
        for (from, to) in ranges {
            match joined.last_mut() {
                Some(last) if from <= last.1 => last.1 = last.1.max(to),
                _ => joined.push((from, to)),
            }
        }
        let whole = joined[0] == (Frames::ZERO, clip.length);
        // From the end, so the places of earlier pieces stay right.
        for (from, to) in joined.into_iter().rev() {
            if to < self.t.main[i].length {
                self.split_piece(i, to);
            }
            let mut piece = i;
            if from > Frames::ZERO {
                self.split_piece(i, from);
                piece = i + 1;
            }
            self.t.main[piece].cut = self.cut_note(why, whole);
            self.made.clips.push(self.t.main[piece].id);
        }
        Ok(())
    }

    pub(super) fn delete(&mut self, clips: &[ClipId], leave_gap: bool, why: &str) -> Outcome {
        let shown_before = lay_out(self.t).items.len();
        let mut deleted = 0;
        for id in clips {
            let i = self.index(*id)?;
            let clip = &self.t.main[i];
            if !clip.is_live() {
                continue;
            }
            if clip.source == Source::Gap {
                self.t.main.remove(i);
                continue;
            }
            if self.by.must_respect_the_person() && !clip.kept.is_empty() {
                self.made
                    .left_alone
                    .push(format!("c{}: the person brought this footage back", id.0));
                continue;
            }
            let length = clip.length;
            self.t.main[i].cut = self.cut_note(why, true);
            self.made.clips.push(*id);
            deleted += 1;
            if leave_gap {
                let gap = self.new_gap(length, self.t.main[i].slice);
                self.t.main.insert(i + 1, gap);
            }
        }
        drop_lost_items(self.t);
        let gone = shown_before.saturating_sub(lay_out(self.t).items.len());
        if deleted > 0 && gone > 0 {
            let clips = if deleted == 1 {
                "clip".to_string()
            } else {
                format!("{deleted} clips")
            };
            let things = if gone == 1 {
                "1 thing".to_string()
            } else {
                format!("{gone} things")
            };
            self.made
                .notes
                .push(format!("Deleted {clips} and {things} on it"));
        }
        Ok(())
    }

    pub(super) fn cut_stretch(
        &mut self,
        from: Frames,
        to: Frames,
        leave_gap: bool,
        why: &str,
    ) -> Outcome {
        if to <= from {
            return Err(refused("nothing_to_cut", "The stretch has no length."));
        }
        let first = self.index_at_frame(from);
        let end = self.index_at_frame(to);
        let mut length = Frames::ZERO;
        for i in first..end {
            if self.t.main[i].is_live() {
                length = length + self.t.main[i].length;
                self.t.main[i].cut = self.cut_note(why, false);
                self.made.clips.push(self.t.main[i].id);
            }
        }
        if leave_gap && length > Frames::ZERO {
            let slice = end.checked_sub(1).and_then(|i| self.t.main[i].slice);
            let gap = self.new_gap(length, slice);
            self.t.main.insert(end, gap);
        }
        // A gap that is cut has nothing to bring back.
        self.t
            .main
            .retain(|c| c.is_live() || c.source != Source::Gap);
        drop_lost_items(self.t);
        Ok(())
    }

    pub(super) fn bring_back(&mut self, clips: &[ClipId]) -> Outcome {
        let rate = self.t.rate;
        for id in clips {
            let i = self.index(*id)?;
            if let Some(slice) = self.t.main[i].slice.and_then(|s| self.t.slice(s))
                && slice.state == SliceState::Dropped
            {
                return Err(refused(
                    "dropped",
                    format!(
                        "s{} is dropped. Keep the slice again to bring its clips back.",
                        slice.id.0
                    ),
                ));
            }
            let Some(note) = self.t.main[i].cut.take() else {
                continue;
            };
            let length = self.t.main[i].length;
            // If it left a gap behind, it goes back into that gap.
            if self
                .t
                .main
                .get(i + 1)
                .is_some_and(|next| next.source == Source::Gap && next.length == length)
            {
                self.t.main.remove(i + 1);
                drop_lost_items(self.t);
            }
            if self.by.author == Author::Person {
                let clip = &mut self.t.main[i];
                clip.kept.push(Span {
                    from: clip.start,
                    to: clip.end(rate),
                });
            }
            let mut now = i;
            if !note.whole {
                self.join_with_next(i);
                if i > 0 && self.join_with_next(i - 1) {
                    now = i - 1;
                }
            }
            self.made.clips.push(self.t.main[now].id);
        }
        Ok(())
    }

    /// Glue two live pieces back into one clip, if nobody could tell the difference.
    fn join_with_next(&mut self, i: usize) -> bool {
        let rate = self.t.rate;
        let (Some(a), Some(b)) = (self.t.main.get(i), self.t.main.get(i + 1)) else {
            return false;
        };
        let same_look =
            a.volume == b.volume && a.muted == b.muted && a.framing == b.framing && a.fit == b.fit;
        let no_fade = a.fade_out == Frames::ZERO
            && b.fade_in == Frames::ZERO
            && b.sound_early == Frames::ZERO;
        if !a.is_live() || !b.is_live() || !runs_on(a, b, rate) || !same_look || !no_fade {
            return false;
        }
        let b = self.t.main.remove(i + 1);
        let a = &mut self.t.main[i];
        a.length = a.length + b.length;
        a.fade_out = b.fade_out;
        add_missing(&mut a.caption_edits, b.caption_edits);
        add_missing(&mut a.by_hand, b.by_hand);
        add_missing(&mut a.kept, b.kept);
        let id = a.id;
        rehome(
            &mut self.t.items,
            &mut self.t.animations,
            &[b.id],
            &[(id, BEGINNING, END)],
        );
        true
    }

    /// Trimming in hides footage in a switched-off piece beside the clip. Trimming out uses that up
    /// first, then takes more of the file.
    pub(super) fn trim(&mut self, id: ClipId, edge: Edge, to: Ticks) -> Outcome {
        let i = self.index(id)?;
        let part = if edge == Edge::Start {
            Part::Start
        } else {
            Part::End
        };
        if self.is_left_alone(i, part) {
            return Ok(());
        }
        let rate = self.t.rate;
        let clip = self.t.main[i].clone();
        if !clip.is_live() {
            return Err(refused(
                "already_cut",
                format!("c{} is cut. Bring it back first.", id.0),
            ));
        }
        let footage = self.footage_length(&clip.source);
        const NO_LIMIT: i64 = i64::MAX / 4;
        // How many frames come off this edge. Below zero: how many are added.
        let off = match edge {
            Edge::Start => {
                let most_added = footage.map_or(NO_LIMIT, |_| -clip.offset_of(Ticks::ZERO, rate).0);
                clip.offset_of(to, rate)
                    .0
                    .clamp(-most_added.max(0), clip.length.0 - 1)
            }
            Edge::End => {
                let longest = footage.map_or(NO_LIMIT, |length| {
                    clip.offset_of(length, rate).0.max(clip.length.0)
                });
                clip.length.0 - clip.offset_of(to, rate).0.clamp(1, longest)
            }
        };
        if off == 0 {
            return Ok(());
        }
        match (footage, self.hidden_beside(i, edge)) {
            (None, _) => self.move_edge(i, edge, Frames(off)),
            (Some(_), Some(hidden)) => {
                let shared = Frames(off.max(-self.t.main[hidden].length.0));
                self.move_edge(i, edge, Frames(off));
                self.move_edge(
                    hidden,
                    if edge == Edge::Start {
                        Edge::End
                    } else {
                        Edge::Start
                    },
                    Frames(-shared.0),
                );
                self.share_anchors(i, hidden, edge);
                if self.t.main[hidden].length == Frames::ZERO {
                    self.t.main.remove(hidden);
                }
            }
            (Some(_), None) => {
                self.move_edge(i, edge, Frames(off));
                if off > 0 {
                    let start = if edge == Edge::Start {
                        clip.start
                    } else {
                        self.t.main[i].end(rate)
                    };
                    let mut gone = Clip {
                        start,
                        length: Frames(off),
                        cut: self.cut_note("", false),
                        ..clip.clone()
                    };
                    gone.id = ClipId(new_id(self.next_id));
                    (gone.fade_in, gone.fade_out, gone.sound_early) =
                        (Frames::ZERO, Frames::ZERO, Frames::ZERO);
                    let (hidden, now) = if edge == Edge::Start {
                        (i, i + 1)
                    } else {
                        (i + 1, i)
                    };
                    self.t.main.insert(hidden, gone);
                    self.share_anchors(now, hidden, edge);
                }
            }
        }
        let i = self.index(id)?;
        let clip = &mut self.t.main[i];
        clip.fade_in = clip.fade_in.min(clip.length);
        clip.fade_out = clip.fade_out.min(clip.length - clip.fade_in);
        self.remember_by_hand(i, part);
        Ok(())
    }

    /// The switched-off piece that holds the footage just past this edge, if there is one.
    fn hidden_beside(&self, i: usize, edge: Edge) -> Option<usize> {
        let beside = if edge == Edge::Start {
            i.checked_sub(1)?
        } else {
            i + 1
        };
        let (first, second) = (
            self.t.main.get(i.min(beside))?,
            self.t.main.get(i.max(beside))?,
        );
        let hidden = !self.t.main[beside].is_live() && runs_on(first, second, self.t.rate);
        hidden.then_some(beside)
    }

    /// Take frames off one edge, or add them when `off` is below zero.
    fn move_edge(&mut self, i: usize, edge: Edge, off: Frames) {
        let rate = self.t.rate;
        let clip = &mut self.t.main[i];
        if edge == Edge::Start && !matches!(clip.source, Source::Gap | Source::Freeze { .. }) {
            clip.start = clip.footage_at(off, rate);
        }
        clip.length = clip.length - off;
    }

    /// After an edge moved, things on the footage belong to whichever piece holds it now.
    fn share_anchors(&mut self, clip: usize, hidden: usize, edge: Edge) {
        let rate = self.t.rate;
        let (c, h) = (&self.t.main[clip], &self.t.main[hidden]);
        let ids = [c.id, h.id];
        let pieces = match edge {
            _ if h.length == Frames::ZERO => vec![(c.id, BEGINNING, END)],
            Edge::Start => vec![(h.id, BEGINNING, c.start), (c.id, c.start, END)],
            Edge::End => vec![(c.id, BEGINNING, c.end(rate)), (h.id, c.end(rate), END)],
        };
        rehome(&mut self.t.items, &mut self.t.animations, &ids, &pieces);
    }

    pub(super) fn move_clips(&mut self, clips: &[ClipId], after: Option<ClipId>) -> Outcome {
        if after.is_some_and(|a| clips.contains(&a)) {
            return Err(refused("cannot_move", "A clip cannot go after itself."));
        }
        let mut places: Vec<usize> = clips
            .iter()
            .map(|id| self.index(*id))
            .collect::<Result<_, _>>()?;
        places.sort_unstable();
        places.dedup();
        let mut moved: Vec<Clip> = Vec::new();
        for i in places.into_iter().rev() {
            if self.is_left_alone(i, Part::Order) {
                continue;
            }
            self.remember_by_hand(i, Part::Order);
            let (from, to) = self.with_cut_pieces(i);
            let group: Vec<Clip> = self.t.main.drain(from..to).collect();
            moved.splice(0..0, group);
        }
        let place = match after {
            None => 0,
            Some(id) => self.with_cut_pieces(self.index(id)?).1,
        };
        self.t.main.splice(place..place, moved);
        Ok(())
    }

    /// A clip and the cut pieces that belong to it: those its footage runs into, and those that run
    /// into it, unless they belong to the clip before.
    pub(super) fn with_cut_pieces(&self, i: usize) -> (usize, usize) {
        let (main, rate) = (&self.t.main, self.t.rate);
        let mut to = i + 1;
        while to < main.len() && !main[to].is_live() && runs_on(&main[to - 1], &main[to], rate) {
            to += 1;
        }
        let mut from = i;
        while from > 0 && !main[from - 1].is_live() && runs_on(&main[from - 1], &main[from], rate) {
            from -= 1;
        }
        if from > 0 && main[from - 1].is_live() && runs_on(&main[from - 1], &main[from], rate) {
            from = i;
        }
        (from, to)
    }

    /// Where in the list a new clip goes so that it starts at this frame. Splits the clip there if needed.
    pub(super) fn index_at_frame(&mut self, frame: Frames) -> usize {
        let mut start = Frames::ZERO;
        for i in 0..self.t.main.len() {
            if !self.t.main[i].is_live() {
                continue;
            }
            let end = start + self.t.main[i].length;
            if frame <= start {
                return i;
            }
            if frame < end {
                self.split_piece(i, frame - start);
                return i + 1;
            }
            start = end;
        }
        self.t.main.len()
    }

    pub(super) fn insert(&mut self, pieces: &[NewPiece], at: InsertAt) -> Outcome {
        if pieces.is_empty() {
            return Err(refused("nothing_chosen", "There is nothing to add."));
        }
        let first = match at {
            InsertAt::Start => 0,
            InsertAt::End => self.t.main.len(),
            InsertAt::After(id) => self.with_cut_pieces(self.index(id)?).1,
            InsertAt::Frame(frame) => self.index_at_frame(frame),
        };
        self.put_in(pieces, first, None)?;
        self.join_surrounding(first, pieces.len());
        Ok(())
    }

    /// Make clips of the pieces and put them in Main from this place on.
    pub(super) fn put_in(
        &mut self,
        pieces: &[NewPiece],
        first: usize,
        slice: Option<SliceId>,
    ) -> Outcome {
        if self.t.main.is_empty() {
            self.take_after_first_video(pieces);
        }
        for (offset, piece) in pieces.iter().enumerate() {
            let clip = Clip {
                slice,
                ..self.new_clip(piece)?
            };
            self.made.clips.push(clip.id);
            self.t.main.insert(first + offset, clip);
        }
        Ok(())
    }

    fn new_clip(&mut self, piece: &NewPiece) -> Result<Clip, Refused> {
        if let Source::Media(id) | Source::Freeze { media: id, .. } = &piece.source {
            let media = self
                .media
                .iter()
                .find(|m| m.id == *id)
                .ok_or_else(|| no_media(*id))?;
            if media.kind.size().is_none() {
                return Err(refused(
                    "wrong_lane",
                    format!(
                        "{} is sound. It goes on Music or Sound effects.",
                        media.name
                    ),
                ));
            }
        }
        let Span { mut from, mut to } = piece.span;
        match self.footage_length(&piece.source) {
            Some(length) => {
                from = from.clamp(Ticks::ZERO, length);
                to = to.clamp(from, length);
            }
            None => (from, to) = (Ticks::ZERO, to - from),
        }
        let length = self.t.rate.frames(to - from, 100);
        if length < Frames(1) {
            return Err(refused("too_short", "That piece has no length."));
        }
        Ok(Clip::new(
            ClipId(new_id(self.next_id)),
            piece.source.clone(),
            from,
            length,
        ))
    }

    /// The first video decides the frame rate, the shape and whether captions start switched on.
    fn take_after_first_video(&mut self, pieces: &[NewPiece]) {
        for piece in pieces {
            let Source::Media(id) = piece.source else {
                continue;
            };
            let Some(media) = self.media.iter().find(|m| m.id == id) else {
                continue;
            };
            let MediaKind::Video {
                rate,
                width,
                height,
                ..
            } = media.kind
            else {
                continue;
            };
            // Things already on other lanes were placed in frames of the old rate.
            if self.t.items.is_empty() {
                let too_fast = rate.frames > 60 * rate.seconds;
                self.t.rate = if too_fast {
                    Rate {
                        frames: 60,
                        seconds: 1,
                    }
                } else {
                    rate
                };
            }
            if !self.t.shape_chosen {
                self.t.shape = Shape::closest_to(width, height);
                self.t.shape_chosen = true;
            }
            if self.library.facts.get(&id).and_then(|f| f.words_on_picture) == Some(true) {
                self.t.captions.on = false;
            }
            return;
        }
    }

    pub(super) fn freeze(&mut self, id: ClipId, at: Ticks, length: Frames) -> Outcome {
        let i = self.index(id)?;
        let clip = &self.t.main[i];
        let Source::Media(media) = clip.source else {
            return Err(refused("not_a_video", "Only a video can be frozen."));
        };
        if length < Frames(1) || !clip.is_live() {
            return Err(refused("too_short", "That freeze frame has no length."));
        }
        let offset = clip
            .offset_of(at, self.t.rate)
            .clamp(Frames::ZERO, clip.length);
        let inside = offset > Frames::ZERO && offset < clip.length;
        let mut frozen = Clip::new(ClipId(0), Source::Freeze { media, at }, Ticks::ZERO, length);
        (frozen.framing, frozen.fit, frozen.slice) = (clip.framing, clip.fit, clip.slice);
        if inside {
            self.split_piece(i, offset);
        }
        frozen.id = ClipId(new_id(self.next_id));
        self.made.clips.push(frozen.id);
        let place = if offset == Frames::ZERO { i } else { i + 1 };
        self.t.main.insert(place, frozen);
        Ok(())
    }

    pub(super) fn change_clips(&mut self, clips: &[ClipId], to: &ClipChange) -> Outcome {
        let rate = self.t.rate;
        let sound = to.volume.is_some() || to.muted.is_some() || to.sound_early.is_some();
        let look = to.framing.is_some()
            || to.fit.is_some()
            || to.crop.is_some()
            || to.speed_percent.is_some()
            || to.fade_in.is_some()
            || to.fade_out.is_some();
        if let Some(crop) = &to.crop {
            super::creative::check_crop(crop)?;
        }
        for id in clips {
            let i = self.index(*id)?;
            if (sound && self.is_left_alone(i, Part::Sound))
                || (look && self.is_left_alone(i, Part::Look))
            {
                continue;
            }
            let clip = &mut self.t.main[i];
            if let Some(speed) = to.speed_percent {
                let footage = clip.end(rate) - clip.start;
                clip.speed_percent = speed.clamp(25, 400);
                clip.length = rate.frames(footage, clip.speed_percent).max(Frames(1));
            }
            clip.volume = to.volume.unwrap_or(clip.volume).min(200);
            clip.muted = to.muted.unwrap_or(clip.muted);
            clip.sound_early = to.sound_early.unwrap_or(clip.sound_early).max(Frames::ZERO);
            clip.fade_in = to
                .fade_in
                .unwrap_or(clip.fade_in)
                .clamp(Frames::ZERO, clip.length);
            clip.fade_out = to
                .fade_out
                .unwrap_or(clip.fade_out)
                .clamp(Frames::ZERO, clip.length - clip.fade_in);
            if let Some(f) = to.framing {
                clip.framing = Framing {
                    scale: f.scale.clamp(1.0, 4.0),
                    x: f.x.clamp(0.0, 1.0),
                    y: f.y.clamp(0.0, 1.0),
                };
            }
            clip.fit = to.fit.or(clip.fit);
            clip.crop = to.crop.unwrap_or(clip.crop);
            if sound {
                self.remember_by_hand(i, Part::Sound);
            }
            if look {
                self.remember_by_hand(i, Part::Look);
            }
        }
        Ok(())
    }

    pub(super) fn edit_caption(&mut self, id: ClipId, edit: &CaptionEdit) -> Outcome {
        let i = self.index(id)?;
        if self.is_left_alone(i, Part::Text) {
            return Ok(());
        }
        // A break and a join at the same word cancel out. Hiding twice shows it again.
        let opposite = match edit {
            CaptionEdit::BreakBefore(word) => CaptionEdit::JoinBefore(*word),
            CaptionEdit::JoinBefore(word) => CaptionEdit::BreakBefore(*word),
            hide => hide.clone(),
        };
        let edits = &mut self.t.main[i].caption_edits;
        let cancels = edits.contains(&opposite);
        edits.retain(|e| e != edit && *e != opposite);
        if !cancels {
            edits.push(edit.clone());
        }
        self.remember_by_hand(i, Part::Text);
        Ok(())
    }

    /// Only between finished sentences, leaving a breath, never making a stutter: see `pauses`.
    pub(super) fn shorten_pauses(&mut self, clips: &[ClipId], strength: Strength) -> Outcome {
        let rate = self.t.rate;
        let targets: Vec<ClipId> = if clips.is_empty() {
            self.t
                .main
                .iter()
                .filter(|c| c.is_live())
                .map(|c| c.id)
                .collect()
        } else {
            clips
                .iter()
                .map(|id| self.index(*id).map(|i| self.t.main[i].id))
                .collect::<Result<_, _>>()?
        };
        let (mut cuts, mut seconds, mut kept, mut heard, mut unheard) = (0, 0.0, 0, 0, 0);
        for id in targets {
            let clip = self.t.main[self.index(id)?].clone();
            let Source::Media(media) = clip.source else {
                continue;
            };
            if !clip.is_live() {
                continue;
            }
            let Some(speech) = self.library.speech.get(&media) else {
                unheard += 1;
                continue;
            };
            heard += 1;
            let plan = pauses::plan(
                speech,
                Span {
                    from: clip.start,
                    to: clip.end(rate),
                },
                strength,
            );
            kept += plan.kept;
            if !plan.cuts.is_empty() {
                self.cut(id, &plan.cuts, "pause")?;
                cuts += plan.cuts.len();
                seconds += plan.seconds_cut();
            }
        }
        if heard == 0 && unheard > 0 {
            return Err(refused(
                "no_words",
                "The words are not written down yet, so pauses cannot be found. Try again in a moment.",
            ));
        }
        let mut note = if cuts == 0 {
            "No pauses were shortened.".to_string()
        } else {
            format!("Shortened {cuts} pauses, {seconds:.1} s out. A breath is left in each.")
        };
        if kept > 0 {
            note.push_str(&format!(
                " Kept {kept} where cutting would leave a piece under {} s.",
                pauses::SHORTEST_PIECE
            ));
        }
        if unheard > 0 {
            note.push_str(&format!(" {unheard} clips have no words yet."));
        }
        self.made.notes.push(note);
        Ok(())
    }
}

fn add_missing<T: PartialEq>(list: &mut Vec<T>, more: Vec<T>) {
    for thing in more {
        if !list.contains(&thing) {
            list.push(thing);
        }
    }
}

/// Point anchors on any of the `old` clips at the piece that now holds their moment.
fn rehome(
    items: &mut [Item],
    animations: &mut [Animation],
    old: &[ClipId],
    pieces: &[(ClipId, Ticks, Ticks)],
) {
    let point = |anchor: &mut Anchor| {
        if let Anchor::Moment { clip, at } = anchor
            && old.contains(clip)
            && let Some(piece) = pieces
                .iter()
                .find(|(_, from, to)| *at >= *from && *at < *to)
        {
            *clip = piece.0;
        }
    };
    for item in items {
        point(&mut item.start);
        if let End::At(anchor) = &mut item.end {
            point(anchor);
        }
        // The times inside a thing (moves, faces, the words in a bubble) follow the footage too.
        match &mut item.what {
            What::Character {
                faces, moves, say, ..
            } => {
                faces.iter_mut().for_each(|(a, _)| point(a));
                moves.iter_mut().for_each(|m| {
                    point(&mut m.from);
                    m.until.iter_mut().for_each(&point);
                });
                say.iter_mut().for_each(|b| point(&mut b.from));
            }
            What::Prop { moves, .. } | What::Picture { moves, .. } => {
                moves.iter_mut().for_each(|m| {
                    point(&mut m.from);
                    m.until.iter_mut().for_each(&point);
                });
            }
            _ => {}
        }
    }
    for animation in animations {
        animation.keys.iter_mut().for_each(|k| point(&mut k.at));
    }
}
