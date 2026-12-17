//! Raw footage: the recording after the reel that nobody edited yet. It never touches `main`, so
//! the reel's length, playing and export need no exceptions. See REEL.md.

use super::*;
use crate::library::Span;
use crate::time::Ticks;

impl Edit<'_> {
    pub(super) fn add_raw(&mut self, part: &RawPart) -> Outcome {
        let length = self.recording_length(part.media)?;
        let span = part.span;
        if span.from < Ticks::ZERO || span.to > length || span.from >= span.to {
            return Err(refused(
                "outside_file",
                "That stretch is not inside the file. Give a start and end within its length.",
            ));
        }
        self.t.raw.push(part.clone());
        Ok(())
    }

    pub(super) fn use_raw(&mut self, to: Ticks, media: Option<MediaId>) -> Outcome {
        let of_file = |p: &RawPart| media.is_none_or(|m| p.media == m);
        let i = self
            .t
            .raw
            .iter()
            .position(|p| of_file(p) && !p.is_used_up())
            .or_else(|| self.t.raw.iter().rposition(of_file))
            .ok_or_else(|| {
                refused(
                    "no_raw",
                    "This edit has no raw footage. Put a long recording on an empty edit, or make a clip raw from its menu.",
                )
            })?;
        let length = self.recording_length(self.t.raw[i].media)?;
        if to < Ticks::ZERO || to > length {
            return Err(refused(
                "outside_file",
                "That time is not inside the recording.",
            ));
        }
        let part = &mut self.t.raw[i];
        // Past its end only uses it up: the part never grows on its own.
        part.span.from = to.min(part.span.to);
        Ok(())
    }

    /// Takes `cut` of a recording off the raw footage. Parts that lie wholly inside it go; one that
    /// sticks out on one side is shortened; one that sticks out on both sides is split in two.
    pub(super) fn remove_raw(&mut self, media: MediaId, cut: Span) -> Outcome {
        let mut left = Vec::with_capacity(self.t.raw.len() + 1);
        let mut touched = false;
        for part in self.t.raw.iter().cloned() {
            let (from, to) = (part.span.from, part.span.to);
            if part.media != media || part.is_used_up() || cut.to <= from || cut.from >= to {
                left.push(part);
                continue;
            }
            touched = true;
            if cut.from > from {
                left.push(RawPart {
                    media,
                    span: Span { from, to: cut.from },
                });
            }
            if cut.to < to {
                left.push(RawPart {
                    media,
                    span: Span { from: cut.to, to },
                });
            }
        }
        if !touched {
            return Err(refused(
                "no_raw_there",
                "There is no raw footage of that file in that stretch.",
            ));
        }
        self.t.raw = left;
        Ok(())
    }

    pub(super) fn make_raw(&mut self, clips: &[ClipId]) -> Outcome {
        let mut parts = Vec::new();
        for id in clips {
            let i = self.index(*id)?;
            let clip = &self.t.main[i];
            let Source::Media(media) = clip.source else {
                return Err(not_a_recording());
            };
            self.recording_length(media)?;
            if !clip.is_live() {
                return Err(refused(
                    "is_cut",
                    format!("c{} is cut out. Bring it back first.", id.0),
                ));
            }
            let tied = |a: &Anchor| matches!(a, Anchor::Moment { clip, .. } if clip == id);
            if self
                .t
                .items
                .iter()
                .any(|it| tied(&it.start) || matches!(&it.end, End::At(a) if tied(a)))
            {
                return Err(refused(
                    "has_things_on_it",
                    format!(
                        "Things on other lanes are tied to c{}. Move or remove them first.",
                        id.0
                    ),
                ));
            }
            parts.push((
                i,
                RawPart {
                    media,
                    span: Span {
                        from: clip.start,
                        to: clip.end(self.t.rate),
                    },
                },
            ));
        }
        // In playing order, whatever order they were chosen in.
        parts.sort_by_key(|(i, _)| *i);
        parts.dedup_by_key(|(i, _)| *i);
        for (i, _) in parts.iter().rev() {
            self.t.main.remove(*i);
        }
        self.t.raw.extend(parts.into_iter().map(|(_, part)| part));
        Ok(())
    }

    /// The length of a video or sound file. Pictures cannot be raw footage.
    fn recording_length(&self, id: MediaId) -> Result<Ticks, Refused> {
        let media = self
            .media
            .iter()
            .find(|m| m.id == id)
            .ok_or_else(|| no_media(id))?;
        match media.kind {
            MediaKind::Video { length, .. } | MediaKind::Sound { length } => Ok(length),
            _ => Err(not_a_recording()),
        }
    }
}

fn not_a_recording() -> Refused {
    refused(
        "not_a_recording",
        "Only video and sound can be raw footage.",
    )
}
