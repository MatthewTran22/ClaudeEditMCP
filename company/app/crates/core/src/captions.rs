//! Captions are worked out from the words, never stored. A cut line loses its caption, and a line
//! that comes back gets it back.

use serde::{Deserialize, Serialize};

use crate::layout::Layout;
use crate::library::Library;
use crate::project::*;
use crate::time::{Frames, Ticks};
use crate::words::{ShownWord, ends_sentence, shown_words};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Caption {
    pub clip: ClipId,
    pub from: Frames,
    pub to: Frames,
    pub words: Vec<CaptionWord>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaptionWord {
    pub key: WordKey,
    /// When it is said, on the timeline.
    pub from: Frames,
    pub text: String,
}

impl Caption {
    pub fn text(&self) -> String {
        self.words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

const LONG_PAUSE: f64 = 0.4;
const STAYS_AFTER: f64 = 0.2;

/// Every caption of a timeline, in order. Empty when captions are off.
pub fn captions(
    project: &Project,
    library: &Library,
    t: &Timeline,
    layout: &Layout,
) -> Vec<Caption> {
    let mut all = Vec::new();
    if !t.captions.on {
        return all;
    }
    for placed in &layout.clips {
        let clip = &t.main[placed.index];
        let Source::Media(id) = clip.source else {
            continue;
        };
        let (Some(media), Some(speech)) = (project.media(id), library.speech.get(&id)) else {
            continue;
        };
        let mut words = shown_words(media, speech, clip.start, clip.end(t.rate));
        words.retain(|w| !is_hidden(clip, w.key));
        let frame =
            |at: Ticks| placed.from + clip.offset_of(at, t.rate).clamp(Frames::ZERO, clip.length);

        let mut group: Vec<ShownWord> = Vec::new();
        for word in words {
            if group
                .last()
                .is_some_and(|last| starts_new(clip, last, &word, group.len(), t.captions.words))
            {
                all.push(caption_from(clip.id, &group, &frame));
                group.clear();
            }
            group.push(word);
        }
        if !group.is_empty() {
            all.push(caption_from(clip.id, &group, &frame));
        }
    }
    // A caption never stays past the start of the next one.
    for i in 1..all.len() {
        let next = all[i].from;
        all[i - 1].to = all[i - 1].to.min(next);
    }
    all.retain(|c| c.to > c.from);
    all
}

fn is_hidden(clip: &Clip, key: WordKey) -> bool {
    clip.caption_edits
        .iter()
        .any(|e| matches!(e, CaptionEdit::Hide { first, last } if *first <= key && key <= *last))
}

fn starts_new(clip: &Clip, last: &ShownWord, word: &ShownWord, length: usize, most: u8) -> bool {
    if clip
        .caption_edits
        .contains(&CaptionEdit::BreakBefore(word.key))
    {
        return true;
    }
    if clip
        .caption_edits
        .contains(&CaptionEdit::JoinBefore(word.key))
    {
        return false;
    }
    length >= usize::from(most)
        || (word.start - last.end).seconds() > LONG_PAUSE
        || ends_sentence(&last.text)
}

fn caption_from(clip: ClipId, group: &[ShownWord], frame: &impl Fn(Ticks) -> Frames) -> Caption {
    let words = group
        .iter()
        .map(|w| CaptionWord {
            key: w.key,
            from: frame(w.start),
            text: w.text.clone(),
        })
        .collect();
    let end = group.last().map_or(Ticks::ZERO, |w| w.end) + Ticks::from_seconds(STAYS_AFTER);
    Caption {
        clip,
        from: frame(group.first().map_or(Ticks::ZERO, |w| w.start)),
        to: frame(end),
        words,
    }
}
