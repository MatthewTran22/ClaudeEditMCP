//! Bringing files into the project, and putting them where they were dropped, as one step.

use std::path::{Path, PathBuf};

use editor_core::apply::By;
use editor_core::*;
use editor_desk::{Draft, add};
use editor_messages::{ImportTo, Reply};

use crate::Engine;

const IMAGE_SECONDS: f64 = 4.0;
/// Sounds shorter than this go to Sound effects, longer ones to Music.
const SHORT_SOUND: f64 = 10.0;

impl Engine {
    pub(crate) fn import(&self, paths: &[PathBuf], to: &ImportTo) -> Result<Reply, Refused> {
        let open = self.open();
        let mut sorted = paths.to_vec();
        sorted.sort();
        let (mut found, mut problems) = (Vec::new(), Vec::new());
        let mut twins = Vec::new();
        let now = open.desk.now();
        let known = &now.project.media;
        for path in &sorted {
            match open.media.probe(path) {
                Ok(media) => {
                    // Same content as something already listed, under another path (a second drop of
                    // a browser file is saved under a new path): say so, so it is not a silent copy.
                    let twin = known
                        .iter()
                        .any(|m| m.fingerprint == media.fingerprint && m.path != media.path);
                    if twin {
                        twins.push(format!(
                            "{} is already in your project. It was added again.",
                            media.name
                        ));
                    }
                    found.push(media);
                }
                Err(problem) => problems.push(problem),
            }
        }
        if found.is_empty() {
            // Every file is named, not only the first.
            let all: Vec<String> = problems.into_iter().map(|p| p.message).collect();
            return Err(if all.is_empty() {
                refused("nothing_chosen", "No file was chosen.")
            } else {
                refused("cannot_read", all.join(" "))
            });
        }
        let title = if found.len() == 1 {
            format!("Add {}", found[0].name)
        } else {
            format!("Add {} files", found.len())
        };
        // The notes go in before the change is announced: the window shows the ones in the announcement,
        // and only the page that asked would see ones added to the reply afterwards.
        let made = open
            .desk
            .edit_with(&title, |draft| {
                let mut made = add_files(draft, &found, to)?;
                made.notes.extend(problems.into_iter().map(|p| p.message));
                made.notes.extend(twins);
                Ok(made)
            })?
            .made;
        open.media.new_files(&made.media);
        Ok(Reply::Made(made))
    }

    /// Save a pasted picture inside the project.
    pub(crate) fn keep_picture(&self, png: &[u8]) -> Result<PathBuf, Refused> {
        let path = self.free_pasted_name("Pasted image", "png", true)?;
        std::fs::write(&path, png)
            .map_err(|e| refused("cannot_write", format!("Can't save the picture: {e}")))?;
        Ok(path)
    }

    /// `numbered`: always "name 1", "name 2" (pasted pictures). Otherwise the plain name if it is free (files
    /// that a browser sends, which have names of their own).
    pub fn free_pasted_name(
        &self,
        name: &str,
        ending: &str,
        numbered: bool,
    ) -> Result<PathBuf, Refused> {
        let folder = self.open().desk.folder().join("pasted");
        std::fs::create_dir_all(&folder).map_err(|e| {
            refused(
                "cannot_write",
                format!("Can't use {}: {e}", folder.display()),
            )
        })?;
        let name = Path::new(name)
            .file_name()
            .map_or("file".into(), |n| n.to_string_lossy().to_string());
        let plain = folder.join(format!("{name}.{ending}"));
        if !numbered && !plain.exists() {
            return Ok(plain);
        }
        if !numbered {
            // A file a person dropped keeps the name they know it by, in a folder of its own.
            for n in 1.. {
                let own = folder.join(n.to_string());
                if !own.exists() {
                    std::fs::create_dir_all(&own).map_err(|e| {
                        refused("cannot_write", format!("Can't use {}: {e}", own.display()))
                    })?;
                    return Ok(own.join(format!("{name}.{ending}")));
                }
            }
        }
        let free = (1..)
            .map(|n| folder.join(format!("{name} {n}.{ending}")))
            .find(|p| !p.exists());
        free.ok_or_else(|| refused("cannot_write", "Can't find a free name."))
    }
}

fn add_files(draft: &mut Draft, files: &[Media], to: &ImportTo) -> Result<Made, Refused> {
    let mut all = Made::default();
    let project_was_empty = draft
        .project
        .timelines
        .iter()
        .all(|t| t.main.is_empty() && t.items.is_empty() && t.raw.is_empty());
    let mut after = Frames::ZERO;
    for file in files {
        // The same file twice is one entry in the list, but can be placed again.
        let known = draft
            .project
            .media
            .iter()
            .find(|m| m.path == file.path && m.fingerprint == file.fingerprint)
            .map(|m| m.id);
        let id = match known {
            Some(id) => id,
            None => {
                let made = run(
                    draft,
                    &Command::AddMedia {
                        media: file.clone(),
                    },
                )?;
                let id = made.media.first().copied().unwrap_or_default();
                add(&mut all, made);
                id
            }
        };
        if let Some((command, length)) = place(draft, id, &file.kind, to, after, project_was_empty)
        {
            let made = run(draft, &command)?;
            add(&mut all, made);
            after = after + length;
        }
    }
    Ok(all)
}

fn run(draft: &mut Draft, command: &Command) -> Result<Made, Refused> {
    apply(&mut draft.project, &draft.library, By::PERSON, command)
}

/// The command that puts one file in its place, and how long it lasts. `after` is the length of the
/// files before it: several files go one after another.
fn place(
    draft: &Draft,
    id: MediaId,
    kind: &MediaKind,
    to: &ImportTo,
    after: Frames,
    project_was_empty: bool,
) -> Option<(Command, Frames)> {
    let (timeline, lane, at, middle) = match to {
        ImportTo::List => return None,
        ImportTo::Smart { timeline } => {
            // A long recording is raw footage: the reel starts empty and grows from it.
            if draft.project.timeline(*timeline)?.takes_as_raw(kind) {
                return Some((raw_part(*timeline, id, kind), Frames::ZERO));
            }
            let goes_on_main = project_was_empty && matches!(kind, MediaKind::Video { .. });
            return goes_on_main
                .then(|| (insert(*timeline, id, kind, InsertAt::End), Frames::ZERO));
        }
        ImportTo::Main { timeline, at } if kind.size().is_some() => {
            let rate = draft.project.timeline(*timeline)?.rate;
            let at = match at {
                InsertAt::Frame(frame) => InsertAt::Frame(*frame + after),
                // Each goes after the one before, so the first stays first.
                InsertAt::Start if after > Frames::ZERO => InsertAt::Frame(after),
                other => *other,
            };
            return Some((
                insert(*timeline, id, kind, at),
                rate.frames(length_of(kind), 100),
            ));
        }
        ImportTo::Main { timeline, at } => (
            *timeline,
            LaneKind::Music,
            if let InsertAt::Frame(f) = at {
                *f
            } else {
                Frames::ZERO
            },
            None,
        ),
        ImportTo::Lane { timeline, lane, at } => (*timeline, *lane, *at, None),
        ImportTo::Preview { timeline, at, x, y } => {
            (*timeline, LaneKind::Overlay, *at, Some((*x, *y)))
        }
    };
    let t = draft.project.timeline(timeline)?;
    let length = t.rate.frames(length_of(kind), 100).max(Frames(1));
    let (lane, what) = match kind {
        MediaKind::Sound { length } => {
            let short = length.seconds() < SHORT_SOUND;
            let kind_lane = if short {
                LaneKind::SoundEffects
            } else {
                LaneKind::Music
            };
            let lane = if matches!(lane, LaneKind::Music | LaneKind::SoundEffects) {
                lane
            } else {
                kind_lane
            };
            (
                lane,
                What::Sound {
                    media: id,
                    from: Ticks::ZERO,
                    volume: 100,
                    fade_in: Frames::ZERO,
                    fade_out: Frames::ZERO,
                    talk_percent: 100,
                    under_talk_percent: 100,
                },
            )
        }
        _ => {
            let (width, height) = kind.size()?;
            let mut place = Place::default();
            // Half the frame wide, but never taller than the frame.
            let tall = place.width * t.shape.ratio() * height as f32 / width.max(1) as f32;
            place.width /= tall.max(1.0);
            (place.x, place.y) = middle.unwrap_or((0.5, 0.5));
            (
                LaneKind::Overlay,
                What::Picture {
                    media: id,
                    from: Ticks::ZERO,
                    place,
                    crop: Crop::default(),
                    volume: 100,
                    enter: Motion::default(),
                    leave: Motion::default(),
                    moves: Vec::new(),
                    path: Vec::new(),
                    face: None,
                },
            )
        }
    };
    let start = lay_out(t).anchor_at(t, at + after, lane);
    let item = Item {
        id: ItemId(0),
        lane,
        row: 0,
        start,
        end: End::After(length),
        what,
        by_hand: Vec::new(),
        inside: None,
    };
    Some((Command::AddItem { timeline, item }, length))
}

fn raw_part(timeline: TimelineId, id: MediaId, kind: &MediaKind) -> Command {
    Command::AddRaw {
        timeline,
        part: RawPart {
            media: id,
            span: Span {
                from: Ticks::ZERO,
                to: length_of(kind),
            },
        },
    }
}

fn insert(timeline: TimelineId, id: MediaId, kind: &MediaKind, at: InsertAt) -> Command {
    let span = Span {
        from: Ticks::ZERO,
        to: length_of(kind),
    };
    Command::Insert {
        timeline,
        pieces: vec![NewPiece {
            source: Source::Media(id),
            span,
        }],
        at,
        slice: None,
    }
}

fn length_of(kind: &MediaKind) -> Ticks {
    kind.length().unwrap_or(Ticks::from_seconds(IMAGE_SECONDS))
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_desk::Desk;

    fn video(seconds: f64) -> MediaKind {
        MediaKind::Video {
            length: Ticks::from_seconds(seconds),
            rate: Rate::THIRTY,
            width: 1280,
            height: 720,
            has_sound: true,
        }
    }

    fn command_for(kind: &MediaKind, name: &str) -> Command {
        let folder =
            std::env::temp_dir().join(format!("editor-import-{name}-{}", std::process::id()));
        let desk = Desk::open(&folder, "Test", tokio::sync::broadcast::channel(8).0).unwrap();
        let draft = desk.draft();
        let timeline = draft.project.timelines[0].id;
        let (command, _) = place(
            &draft,
            MediaId(1),
            kind,
            &ImportTo::Smart { timeline },
            Frames::ZERO,
            true,
        )
        .unwrap();
        std::fs::remove_dir_all(folder).ok();
        command
    }

    #[test]
    fn a_long_recording_dropped_on_an_empty_edit_becomes_raw_footage() {
        assert!(matches!(
            command_for(&video(9060.0), "long"),
            Command::AddRaw { .. }
        ));
    }

    #[test]
    fn a_short_video_dropped_on_an_empty_edit_stays_a_clip() {
        assert!(matches!(
            command_for(&video(30.0), "short"),
            Command::Insert { .. }
        ));
    }
}
