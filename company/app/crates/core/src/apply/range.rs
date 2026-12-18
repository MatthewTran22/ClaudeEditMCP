//! Take a stretch of time out of every lane at once and close the gap.

use std::collections::HashSet;

use super::*;
use crate::layout::lay_out;
use crate::time::Frames;

/// What to do with one thing on a lane, worked out before anything moves.
enum Fate {
    Stays,
    Goes,
    /// Starts after the stretch: only things tied to the timeline itself have to move.
    Moves,
    /// Ends inside the stretch: now ends where it begins.
    EndsAtStart {
        length: Frames,
    },
    /// Starts inside the stretch: now starts where it was, and loses this much of its front.
    StartsAtEnd {
        lost: Frames,
        length: Frames,
    },
    /// Begins before and ends after: just shorter.
    Shorter,
}

impl Edit<'_> {
    pub(super) fn delete_range(&mut self, from: Frames, to: Frames, why: &str) -> Outcome {
        if to <= from || from < Frames::ZERO {
            return Err(refused("nothing_to_cut", "The stretch has no length."));
        }
        let cut = to - from;
        let rate = self.t.rate;

        // Where everything is now, before anything moves.
        let before = lay_out(self.t);
        let touches_footage = before.clips.iter().any(|c| c.from < to && c.to > from);
        let fates: Vec<(ItemId, Fate)> = before
            .items
            .iter()
            .map(|p| {
                let fate = if p.to <= from {
                    Fate::Stays
                } else if p.from >= to {
                    Fate::Moves
                } else if p.from >= from && p.to <= to {
                    Fate::Goes
                } else if p.from < from && p.to <= to {
                    Fate::EndsAtStart {
                        length: from - p.from,
                    }
                } else if p.from < from {
                    Fate::Shorter
                } else {
                    Fate::StartsAtEnd {
                        lost: to - p.from,
                        length: p.to - to,
                    }
                };
                (p.id, fate)
            })
            .collect();
        if !touches_footage
            && fates
                .iter()
                .all(|(_, f)| matches!(f, Fate::Stays | Fate::Moves))
        {
            return Err(refused(
                "nothing_to_cut",
                "There is nothing in that stretch.",
            ));
        }

        // Main: cut at the edges, the pieces stay (switched off) so they can come back.
        self.cut_stretch(from, to, false, why)?;
        let cut_clips: HashSet<ClipId> = self.made.clips.iter().copied().collect();

        // Where an anchor goes: tied to the timeline moves with it, tied to a cut piece goes to the join.
        let remap = |a: &mut Anchor| match a {
            Anchor::Timeline(f) => {
                if *f >= to {
                    *f = *f - cut;
                } else if *f > from {
                    *f = from;
                }
            }
            Anchor::Moment { clip, .. } if cut_clips.contains(clip) => {
                *a = Anchor::Timeline(from);
            }
            Anchor::Moment { .. } => {}
        };

        let mut gone = 0;
        for (id, fate) in fates {
            if matches!(fate, Fate::Goes) {
                self.drop_item(id);
                gone += 1;
                continue;
            }
            let video_ticks = |media: MediaId| {
                self.media
                    .iter()
                    .find(|m| m.id == media)
                    .is_some_and(|m| m.kind.length().is_some())
            };
            let Some(index) = self.t.items.iter().position(|i| i.id == id) else {
                continue;
            };
            let item = &mut self.t.items[index];
            match fate {
                Fate::Stays | Fate::Goes => {}
                Fate::Moves | Fate::Shorter => {
                    remap_item(item, &remap);
                    if let (Fate::Shorter, End::After(length)) = (&fate, &mut item.end) {
                        *length = *length - cut;
                    }
                }
                Fate::EndsAtStart { length } => {
                    remap_item(item, &remap);
                    item.end = End::After(length);
                }
                Fate::StartsAtEnd { lost, length } => {
                    item.start = Anchor::Timeline(from);
                    item.end = End::After(length);
                    let advance = rate.footage(lost, 100);
                    match &mut item.what {
                        What::Sound { from, .. } => *from = *from + advance,
                        What::Picture {
                            media, from, path, ..
                        } => {
                            if video_ticks(*media) {
                                *from = *from + advance;
                            }
                            shift_path(path, lost);
                        }
                        What::Character { path, .. } => shift_path(path, lost),
                        _ => {}
                    }
                    remap_inner(item, &remap);
                }
            }
        }
        if gone > 0 {
            self.made.notes.push(format!(
                "Took {} out of the other lanes",
                if gone == 1 {
                    "1 thing".to_string()
                } else {
                    format!("{gone} things")
                }
            ));
        }

        // Animation keys: inside the stretch they go, later ones move earlier.
        let mut emptied = Vec::new();
        for a in &mut self.t.animations {
            a.keys.retain(|k| match k.at {
                Anchor::Timeline(f) => !(f >= from && f < to),
                Anchor::Moment { clip, .. } => !cut_clips.contains(&clip),
            });
            a.keys.iter_mut().for_each(|k| remap(&mut k.at));
            if a.keys.is_empty() {
                emptied.push(a.id);
            }
        }
        self.t.animations.retain(|a| !emptied.contains(&a.id));
        Ok(())
    }
}

fn shift_path(path: &mut [Key], lost: Frames) {
    for k in path.iter_mut() {
        k.at = (k.at - lost).max(Frames::ZERO);
    }
}

/// The end anchor and the times inside a thing.
fn remap_item(item: &mut Item, remap: &impl Fn(&mut Anchor)) {
    remap(&mut item.start);
    if let End::At(a) = &mut item.end {
        remap(a);
    }
    remap_inner(item, remap);
}

fn remap_inner(item: &mut Item, remap: &impl Fn(&mut Anchor)) {
    match &mut item.what {
        What::Character {
            faces, moves, say, ..
        } => {
            faces.iter_mut().for_each(|(a, _)| remap(a));
            moves.iter_mut().for_each(|m| {
                remap(&mut m.from);
                m.until.iter_mut().for_each(remap);
            });
            say.iter_mut().for_each(|b| remap(&mut b.from));
        }
        What::Prop { moves, .. } | What::Picture { moves, .. } => {
            moves.iter_mut().for_each(|m| {
                remap(&mut m.from);
                m.until.iter_mut().for_each(remap);
            });
        }
        _ => {}
    }
}
