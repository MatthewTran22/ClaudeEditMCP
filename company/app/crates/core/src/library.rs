//! What the app worked out from the files. Read only for edits, and not part of undo.

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::project::{Media, MediaId, WordKey};
use crate::time::{TICKS_PER_SECOND, Ticks};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub speech: HashMap<MediaId, Arc<Speech>>,
    pub facts: HashMap<MediaId, Facts>,
    /// The real chat of a recording, beside its words. Not saved in the project, not in undo.
    #[serde(default)]
    pub chat: HashMap<MediaId, Arc<crate::creative::ChatLog>>,
    /// The sounds that come with the app. The same for every project, so never saved with one.
    #[serde(skip)]
    pub sounds: Arc<Vec<LibrarySound>>,
}

/// A sound that comes with the app, free to use.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibrarySound {
    /// "record_scratch"
    pub name: String,
    /// What it is good for, to search in: "a sudden stop, an awkward moment".
    pub good_for: String,
    pub credit: String,
    /// How long after its start the hit comes, so that it can be put exactly on a word.
    pub hit: Ticks,
    /// Ready to be added to a project. Its id means nothing.
    pub media: Media,
}

/// A stretch of a file.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub from: Ticks,
    pub to: Ticks,
}

impl Span {
    /// Zero, never below, for a stretch that ends before it starts.
    pub fn length(&self) -> Ticks {
        Ticks((self.to - self.from).0.max(0))
    }
}

/// What is said in one file, and how loud it is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Speech {
    /// In time order. Each starts at least 10 ms after the one before, so a `WordKey` names one word.
    pub words: Vec<Word>,
    /// Loudness of every 10 ms, 0 to 100. Empty in the page, which has no use for it.
    pub loudness: Vec<u8>,
    /// Stretches of 120 ms or more without talking, in time order.
    pub quiet: Vec<Span>,
    /// Which parts have been listened to, in time order. Grows while Whisper runs, not always from the start.
    pub heard: Vec<Span>,
    pub finished: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub start: Ticks,
    pub end: Ticks,
    pub text: String,
    /// The sound around it was too even to check its times, such as under loud music.
    pub unsure: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Facts {
    /// The picture already has captions on it, so ours start switched off. None: not looked at yet.
    pub words_on_picture: Option<bool>,
    /// Where the words printed on this picture are, as parts of the frame's height: top and bottom.
    /// None: not known, or none. Things on top are kept out of it, and `check()` says when one is not.
    #[serde(default)]
    pub words_band: Option<(f32, f32)>,
    /// Where the streamer's face is on the picture, as parts of the picture. A crop that would cut it
    /// is warned about. None: not known, and nothing is said.
    #[serde(default)]
    pub face_box: Option<crate::creative::Rect>,
}

impl Word {
    pub fn key(&self) -> WordKey {
        WordKey((self.start.0 / (TICKS_PER_SECOND / 100)).max(0) as u32)
    }

    pub fn middle(&self) -> Ticks {
        Ticks((self.start.0 + self.end.0) / 2)
    }
}

impl Speech {
    /// Whether every moment from `from` to `to` has been listened to. A file that is finished is
    /// covered everywhere. A little slack (50 ms) so that parts that meet at a rounded time still join.
    pub fn covers(&self, from: Ticks, to: Ticks) -> bool {
        if self.finished || to <= from {
            return true;
        }
        let slack = Ticks::from_seconds(0.05);
        let mut at = from;
        for span in &self.heard {
            if span.from <= at + slack && span.to > at {
                at = span.to;
            }
        }
        at + slack >= to
    }

    /// How much of `from..to` has been listened to.
    pub fn heard_within(&self, from: Ticks, to: Ticks) -> Ticks {
        if self.finished {
            return (to - from).max(Ticks::ZERO);
        }
        let (mut total, mut upto) = (0i64, from.0);
        for span in &self.heard {
            let (a, b) = (span.from.0.max(upto), span.to.0.min(to.0));
            if b > a {
                total += b - a;
            }
            upto = upto.max(span.to.0);
        }
        Ticks(total)
    }

    /// The stretches that have been listened to, joined where they touch.
    pub fn heard_stretches(&self) -> Vec<Span> {
        let slack = Ticks::from_seconds(0.05);
        let mut out: Vec<Span> = Vec::new();
        for span in &self.heard {
            match out.last_mut() {
                Some(last) if span.from <= last.to + slack => last.to = last.to.max(span.to),
                _ => out.push(*span),
            }
        }
        out
    }

    /// Put in what was just heard in one part of the file, instead of what was there before.
    pub fn put(&mut self, part: &HeardPart) {
        let Span { from, to } = part.span;
        let inside = |at: Ticks| at >= from && at < to;
        self.words.retain(|w| !inside(w.middle()));
        self.words.extend(part.words.iter().cloned());
        self.words.sort_by_key(|w| w.start);
        self.quiet.retain(|q| !inside(q.from));
        self.quiet.extend(part.quiet.iter().copied());
        self.quiet.sort_by_key(|q| q.from);
        self.heard.push(part.span);
        self.heard.sort_by_key(|h| h.from);
        self.heard.dedup();
        self.finished = part.finished;
    }
}

/// The words of one part of a file, as Whisper finishes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeardPart {
    pub span: Span,
    pub words: Vec<Word>,
    pub quiet: Vec<Span>,
    /// This was the last part.
    pub finished: bool,
}
