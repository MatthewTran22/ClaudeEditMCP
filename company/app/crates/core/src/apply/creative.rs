//! The creative things (company/CREATIVE.md): checks for splits, characters, chat and crops; the
//! project's characters; the story; and what happens to things inside a split that goes.

use super::*;
use crate::animation::*;
use crate::creative::*;
use crate::time::Frames;

/// Most cells in one split.
pub const MOST_CELLS: usize = 6;
/// Most characters in a project.
pub const MOST_FIGURES: usize = 100;
/// Most lines written into one chat.
pub const MOST_CHAT_LINES: usize = 200;

fn finite(values: &[f32]) -> bool {
    values.iter().all(|v| v.is_finite())
}

fn sane_place(place: &Place) -> Outcome {
    if !finite(&[place.x, place.y, place.width, place.turn, place.opacity])
        || place.width <= 0.0
        || place.width > 4.0
    {
        return Err(refused(
            "bad_place",
            "Its place or size is not a number the frame can use.",
        ));
    }
    Ok(())
}

impl Edit<'_> {
    /// The rules for the new kinds of thing, run by `check_item` for every add and change.
    pub(super) fn check_creative(&self, item: &Item) -> Outcome {
        match &item.what {
            What::Picture {
                crop, moves, path, ..
            } => {
                check_crop(crop)?;
                self.check_moves(moves, path)?;
            }
            What::Split {
                cells,
                gap,
                length_in,
                length_out,
                ..
            } => {
                if cells.is_empty() || cells.len() > MOST_CELLS {
                    return Err(refused(
                        "bad_cells",
                        format!("A split has 1 to {MOST_CELLS} cells."),
                    ));
                }
                if !gap.is_finite() || !(0.0..=0.5).contains(gap) {
                    return Err(refused("bad_gap", "The gap is 0 to 0.5 of the frame."));
                }
                if *length_in < Frames::ZERO || *length_out < Frames::ZERO {
                    return Err(refused("too_short", "A way in or out cannot be negative."));
                }
                for (n, cell) in cells.iter().enumerate() {
                    let b = &cell.box_;
                    if !finite(&[b.x, b.y, b.width, b.height]) || !b.is_in_frame() {
                        return Err(refused(
                            "cell_outside",
                            format!("Cell {n} is not inside the frame."),
                        ));
                    }
                    if !cell.round.is_finite() || !(0.0..=0.5).contains(&cell.round) {
                        return Err(refused("bad_round", "Round corners are 0 to 0.5."));
                    }
                    check_crop(&cell.crop)?;
                    if let CellSource::Media { media, .. } = &cell.source {
                        let file = self
                            .media
                            .iter()
                            .find(|m| m.id == *media)
                            .ok_or_else(|| no_media(*media))?;
                        if file.kind.size().is_none() {
                            return Err(refused(
                                "wrong_kind",
                                format!("{} cannot be shown in a cell.", file.name),
                            ));
                        }
                    }
                }
            }
            What::Character {
                figure,
                place,
                faces,
                moves,
                path,
                say,
                ..
            } => {
                sane_place(place)?;
                if !self.figures.iter().any(|f| f.id == *figure) {
                    return Err(refused(
                        "no_such_figure",
                        format!("There is no character f{}.", figure.0),
                    ));
                }
                self.check_moves(moves, path)?;
                let anchors = faces
                    .iter()
                    .map(|(a, _)| a)
                    .chain(say.iter().map(|s| &s.from));
                self.check_anchors(anchors)?;
                if say
                    .as_ref()
                    .is_some_and(|s| s.text.chars().count() > 200 || s.length < Frames(1))
                {
                    return Err(refused(
                        "bad_bubble",
                        "Words in a bubble: at most 200 characters, and some time to read them.",
                    ));
                }
            }
            What::Prop { place, moves, .. } => {
                sane_place(place)?;
                self.check_moves(moves, &[])?;
            }
            What::Chat {
                lines,
                log,
                place,
                size,
                every,
                ..
            } => {
                sane_place(place)?;
                if lines.is_empty() && log.is_none() {
                    return Err(refused(
                        "no_lines",
                        "A chat needs lines, or the chat of a recording.",
                    ));
                }
                if lines.len() > MOST_CHAT_LINES {
                    return Err(refused(
                        "too_many_lines",
                        format!(
                            "Write at most {MOST_CHAT_LINES} lines. Use the recording's chat for more."
                        ),
                    ));
                }
                if !size.is_finite() || !(0.01..=0.3).contains(size) || *every < Frames(1) {
                    return Err(refused(
                        "bad_chat",
                        "The size of a chat line is 0.01 to 0.3 of the frame height, and lines need some time between them.",
                    ));
                }
                if let Some(from) = log {
                    if from.to <= from.from {
                        return Err(refused(
                            "bad_span",
                            "The chat stretch ends before it starts.",
                        ));
                    }
                    if !self.media.iter().any(|m| m.id == from.media) {
                        return Err(no_media(from.media));
                    }
                }
            }
            _ => {}
        }
        if let Some((split, n)) = item.inside {
            let inside_ok = matches!(
                item.what,
                What::Picture { .. }
                    | What::Text { .. }
                    | What::Character { .. }
                    | What::Prop { .. }
                    | What::Chat { .. }
            );
            if !inside_ok {
                return Err(refused(
                    "not_inside",
                    "Only pictures, words, characters, props and chat can sit inside a cell.",
                ));
            }
            match self.t.item(split).map(|s| &s.what) {
                Some(What::Split { cells, .. })
                    if usize::from(n) < cells.len() && split != item.id => {}
                Some(What::Split { .. }) => {
                    return Err(refused(
                        "no_such_cell",
                        format!("i{} has no cell {n}.", split.0),
                    ));
                }
                _ => {
                    return Err(refused(
                        "no_such_split",
                        format!("i{} is not a split screen.", split.0),
                    ));
                }
            }
        }
        Ok(())
    }

    fn check_moves(&self, moves: &[Move], path: &[Key]) -> Outcome {
        if moves.len() > 16 || path.len() > 64 {
            return Err(refused(
                "too_many_moves",
                "At most 16 moves and 64 path keys.",
            ));
        }
        if moves
            .iter()
            .any(|m| !m.strength.is_finite() || !(0.0..=3.0).contains(&m.strength))
        {
            return Err(refused("bad_strength", "A move's strength is 0 to 3."));
        }
        if moves
            .iter()
            .any(|m| !m.speed.is_finite() || !(0.25..=4.0).contains(&m.speed))
        {
            return Err(refused("bad_speed", "A move's speed is 0.25 to 4."));
        }
        if path
            .iter()
            .any(|k| !finite(&[k.x, k.y, k.size, k.turn]) || k.size <= 0.0)
            || path.windows(2).any(|p| p[1].at < p[0].at)
            || path.iter().any(|k| k.at < Frames::ZERO)
        {
            return Err(refused(
                "bad_path",
                "Path keys need a size and must come in time order.",
            ));
        }
        self.check_anchors(
            moves
                .iter()
                .flat_map(|m| std::iter::once(&m.from).chain(m.until.as_ref())),
        )
    }

    fn check_anchors<'x>(&self, anchors: impl Iterator<Item = &'x Anchor>) -> Outcome {
        for a in anchors {
            if let Anchor::Moment { clip, .. } = a
                && self.t.clip(*clip).is_none()
            {
                return Err(no_clip(*clip));
            }
        }
        Ok(())
    }

    /// Things inside a cell that is not there any more go back to the full frame.
    pub(super) fn settle_inside(&mut self) {
        let freed = settle_inside(self.t);
        if freed > 0 {
            self.made.notes.push(format!(
                "{freed} things that were inside a split went back to the full frame"
            ));
        }
    }

    pub(super) fn set_story(&mut self, story: &Option<Story>) -> Outcome {
        let Some(story) = story else {
            self.t.story = None;
            return Ok(());
        };
        let cut = |s: &str| -> String { s.trim().chars().take(Story::LONGEST).collect() };
        if story.acts.len() > Story::MOST_ACTS || story.threads.len() > Story::MOST_THREADS {
            return Err(refused(
                "story_too_big",
                format!(
                    "A story has at most {} acts and {} running jokes.",
                    Story::MOST_ACTS,
                    Story::MOST_THREADS
                ),
            ));
        }
        let mut acts = Vec::new();
        for act in &story.acts {
            let (media, from) = act.from;
            if !self.media.iter().any(|m| m.id == media) {
                return Err(no_media(media));
            }
            if act.to <= from {
                return Err(refused(
                    "bad_span",
                    format!("Act \"{}\" ends before it starts.", act.name),
                ));
            }
            if act.beats.len() > Story::MOST_BEATS {
                return Err(refused(
                    "story_too_big",
                    format!("An act has at most {} beats.", Story::MOST_BEATS),
                ));
            }
            let mut beats: Vec<Beat> = act
                .beats
                .iter()
                .map(|b| Beat {
                    what: cut(&b.what),
                    ..b.clone()
                })
                .collect();
            beats.sort_by_key(|b| b.at);
            acts.push(Act {
                name: cut(&act.name),
                change: cut(&act.change),
                beats,
                ..act.clone()
            });
        }
        self.t.story = Some(Story {
            premise: cut(&story.premise),
            goal: cut(&story.goal),
            ending: cut(&story.ending),
            length_goal: story.length_goal.max(Frames::ZERO),
            acts,
            threads: story.threads.iter().map(|s| cut(s)).collect(),
        });
        Ok(())
    }
}

pub(super) fn check_crop(crop: &Crop) -> Outcome {
    if crop.is_valid() {
        Ok(())
    } else {
        Err(refused(
            "bad_crop",
            format!(
                "A crop hides 0 to 1 of each side and leaves at least {:.0}% of the picture.",
                Crop::LEAST * 100.0
            ),
        ))
    }
}

/// Where a thing's place goes when it leaves cell `cell`: the same spot, counted on the full frame.
pub fn leave_cell(what: &mut What, cell: &Rect) {
    let move_place = |p: &mut Place| {
        p.x = cell.x + p.x * cell.width;
        p.y = cell.y + p.y * cell.height;
        p.width *= cell.width;
    };
    match what {
        What::Picture { place, .. } | What::Prop { place, .. } | What::Character { place, .. } => {
            move_place(place)
        }
        What::Text { place, look, .. } => {
            move_place(place);
            look.size *= cell.width;
        }
        What::Chat { place, size, .. } => {
            move_place(place);
            *size *= cell.width;
        }
        _ => {}
    }
}

/// Frees what is inside split `split`, keeping it where it looked. Counts what it freed.
pub(super) fn free_inside_of(t: &mut Timeline, split: ItemId, cells: &[Cell]) -> usize {
    let mut freed = 0;
    for item in &mut t.items {
        if let Some((s, n)) = item.inside
            && s == split
        {
            if let Some(cell) = cells.get(usize::from(n)) {
                leave_cell(&mut item.what, &cell.box_);
            }
            item.inside = None;
            freed += 1;
        }
    }
    freed
}

/// Frees things whose split or cell is gone. They stay where their place says, on the full frame.
pub(super) fn settle_inside(t: &mut Timeline) -> usize {
    let cells: HashMap<ItemId, usize> = t
        .items
        .iter()
        .filter_map(|i| match &i.what {
            What::Split { cells, .. } => Some((i.id, cells.len())),
            _ => None,
        })
        .collect();
    let mut freed = 0;
    for item in &mut t.items {
        if let Some((s, n)) = item.inside
            && cells.get(&s).is_none_or(|len| usize::from(n) >= *len)
        {
            item.inside = None;
            freed += 1;
        }
    }
    freed
}

// ---- The project's characters ----

fn check_figure(media: &[Arc<Media>], f: &Figure) -> Outcome {
    let name = f.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(refused(
            "no_name",
            "Give the character a name of 1 to 60 characters.",
        ));
    }
    if f.parts.len() > 40 {
        return Err(refused(
            "too_many_parts",
            "A character has at most 40 parts.",
        ));
    }
    let ok = |v: &[f32]| v.iter().all(|c| c.is_finite() && c.abs() <= 4.0);
    for part in &f.parts {
        let fine = match &part.shape {
            FigureShape::Rect { x, y, w, h, round } => ok(&[*x, *y, *w, *h, *round]),
            FigureShape::Ellipse { x, y, w, h } => ok(&[*x, *y, *w, *h]),
            FigureShape::Poly(points) => {
                points.len() <= 64 && points.iter().all(|(x, y)| ok(&[*x, *y]))
            }
            FigureShape::Line { x1, y1, x2, y2 } => ok(&[*x1, *y1, *x2, *y2]),
        };
        if !fine || !part.width.is_finite() || !(0.0..=1.0).contains(&part.width) {
            return Err(refused(
                "bad_part",
                "A part's numbers must lie within -4 to 4, and its line width within 0 to 1.",
            ));
        }
    }
    if let Some(face) = &f.face
        && (!ok(&[face.x, face.y]) || !face.size.is_finite() || face.size <= 0.0)
    {
        return Err(refused("bad_part", "The face needs a place and a size."));
    }
    if let Some(picture) = f.picture {
        let file = media
            .iter()
            .find(|m| m.id == picture)
            .ok_or_else(|| no_media(picture))?;
        if file.kind.size().is_none() {
            return Err(refused(
                "wrong_kind",
                format!("{} cannot be the body of a character.", file.name),
            ));
        }
    }
    Ok(())
}

fn no_figure(id: FigureId) -> Refused {
    refused(
        "no_such_figure",
        format!("There is no character f{}.", id.0),
    )
}

pub(super) fn add_figure(draft: &mut Project, figure: &Figure) -> Result<Made, Refused> {
    check_figure(&draft.media, figure)?;
    if draft.figures.len() >= MOST_FIGURES {
        return Err(refused(
            "too_many_figures",
            format!("A project has at most {MOST_FIGURES} characters."),
        ));
    }
    let id = FigureId(new_id(&mut draft.next_id));
    draft.figures.push(Figure {
        id,
        name: figure.name.trim().to_string(),
        ..figure.clone()
    });
    Ok(Made::default())
}

pub(super) fn change_figure(draft: &mut Project, figure: &Figure) -> Result<Made, Refused> {
    check_figure(&draft.media, figure)?;
    let place = draft
        .figures
        .iter()
        .position(|f| f.id == figure.id)
        .ok_or_else(|| no_figure(figure.id))?;
    draft.figures[place] = Figure {
        name: figure.name.trim().to_string(),
        ..figure.clone()
    };
    Ok(Made::default())
}

pub(super) fn remove_figure(
    draft: &mut Project,
    id: FigureId,
    with_uses: bool,
) -> Result<Made, Refused> {
    let name = draft
        .figures
        .iter()
        .find(|f| f.id == id)
        .ok_or_else(|| no_figure(id))?
        .name
        .clone();
    let uses = |i: &Item| matches!(i.what, What::Character { figure, .. } if figure == id);
    let used: usize = draft
        .timelines
        .iter()
        .map(|t| t.items.iter().filter(|i| uses(i)).count())
        .sum();
    if used > 0 && !with_uses {
        return Err(refused(
            "in_use",
            format!("{name} is used {used} times. Remove it and those uses?"),
        ));
    }
    for t in &mut draft.timelines {
        if t.items.iter().any(uses) {
            Arc::make_mut(t).items.retain(|i| !uses(i));
        }
    }
    draft.figures.retain(|f| f.id != id);
    Ok(Made {
        notes: if used > 0 {
            vec![format!("Removed {name} and its {used} uses")]
        } else {
            Vec::new()
        },
        ..Made::default()
    })
}

// ---- Animations ----

impl Edit<'_> {
    fn check_animation(
        &self,
        target: Target,
        property: Property,
        keys: &[Keyframe],
        braces: &[Brace],
    ) -> Outcome {
        if !crate::animation::fits(self.t, target, property) {
            return Err(refused(
                "cannot_animate",
                format!("{} cannot be animated there.", property.name()),
            ));
        }
        if keys.is_empty() || keys.len() > 64 {
            return Err(refused("bad_keys", "An animation has 1 to 64 keys."));
        }
        if keys.iter().any(|k| !k.value.is_finite()) {
            return Err(refused("bad_keys", "A key's value is not a number."));
        }
        self.check_anchors(keys.iter().map(|k| &k.at))?;
        if braces.len() > 8 {
            return Err(refused(
                "bad_braces",
                "At most 8 things strain with one push.",
            ));
        }
        for b in braces {
            if self.t.item(b.item).is_none() {
                return Err(no_item(b.item));
            }
            if !b.strength.is_finite() || !(0.0..=3.0).contains(&b.strength) || !b.angle.is_finite()
            {
                return Err(refused(
                    "bad_braces",
                    "A brace's strength is 0 to 3 and its angle a number.",
                ));
            }
        }
        Ok(())
    }

    fn animation_index(&self, id: AnimationId) -> Result<usize, Refused> {
        self.t
            .animations
            .iter()
            .position(|a| a.id == id)
            .ok_or_else(|| {
                refused(
                    "no_such_animation",
                    format!("There is no animation a{}.", id.0),
                )
            })
    }

    pub(super) fn add_animation(
        &mut self,
        target: Target,
        property: Property,
        keys: &[Keyframe],
        braces: &[Brace],
    ) -> Outcome {
        self.check_animation(target, property, keys, braces)?;
        let old = self
            .t
            .animations
            .iter()
            .position(|a| a.target == target && a.property == property);
        let id = match old {
            Some(i) => self.t.animations[i].id,
            None => AnimationId(new_id(self.next_id)),
        };
        let animation = Animation {
            id,
            target,
            property,
            keys: keys.to_vec(),
            braces: braces.to_vec(),
        };
        match old {
            Some(i) => self.t.animations[i] = animation,
            None => self.t.animations.push(animation),
        }
        self.made.animations.push(id);
        Ok(())
    }

    pub(super) fn set_keyframes(&mut self, id: AnimationId, keys: &[Keyframe]) -> Outcome {
        let i = self.animation_index(id)?;
        if keys.is_empty() {
            self.t.animations.remove(i);
            return Ok(());
        }
        let (target, property, braces) = {
            let a = &self.t.animations[i];
            (a.target, a.property, a.braces.clone())
        };
        self.check_animation(target, property, keys, &braces)?;
        self.t.animations[i].keys = keys.to_vec();
        Ok(())
    }

    pub(super) fn remove_keyframes(&mut self, id: AnimationId, which: &[usize]) -> Outcome {
        let i = self.animation_index(id)?;
        let keys = &mut self.t.animations[i].keys;
        if which.iter().any(|w| *w >= keys.len()) {
            return Err(refused("no_such_key", "There is no key at that place."));
        }
        let mut place = 0;
        keys.retain(|_| {
            place += 1;
            !which.contains(&(place - 1))
        });
        if keys.is_empty() {
            self.t.animations.remove(i);
        }
        Ok(())
    }

    pub(super) fn set_braces(&mut self, id: AnimationId, braces: &[Brace]) -> Outcome {
        let i = self.animation_index(id)?;
        let (target, property, keys) = {
            let a = &self.t.animations[i];
            (a.target, a.property, a.keys.clone())
        };
        self.check_animation(target, property, &keys, braces)?;
        self.t.animations[i].braces = braces.to_vec();
        Ok(())
    }

    pub(super) fn remove_animation(&mut self, id: AnimationId) -> Outcome {
        let i = self.animation_index(id)?;
        self.t.animations.remove(i);
        Ok(())
    }

    pub(super) fn settle_animations(&mut self) {
        let gone = settle_animations_of(self.t);
        if gone > 0 {
            self.made
                .notes
                .push(format!("{gone} animations went with the thing they moved"));
        }
    }
}

/// Animations of what is gone, or of a number the thing no longer has, are taken away with it; so are
/// braces for things that are gone. Gives how many animations went.
pub(super) fn settle_animations_of(t: &mut Timeline) -> usize {
    let before = t.animations.len();
    let keep: Vec<bool> = t
        .animations
        .iter()
        .map(|a| crate::animation::fits(t, a.target, a.property))
        .collect();
    let mut keep = keep.into_iter();
    t.animations.retain(|_| keep.next().unwrap_or(true));
    let items: std::collections::HashSet<ItemId> = t.items.iter().map(|i| i.id).collect();
    for a in &mut t.animations {
        a.braces.retain(|b| items.contains(&b.item));
    }
    before - t.animations.len()
}
