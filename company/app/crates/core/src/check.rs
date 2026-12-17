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

/// The core engineer adds the kinds that are missing here.
pub fn check(_project: &Project, library: &Library, t: &Timeline, layout: &Layout) -> Vec<Warning> {
    let mut found = Vec::new();
    let mut run: Vec<(Frames, ClipId)> = Vec::new();
    for pair in layout.clips.windows(2) {
        let (a, b) = (&t.main[pair[0].index], &t.main[pair[1].index]);
        if runs_on(a, b, t.rate) {
            continue;
        }
        if run.last().is_some_and(|last| (pair[1].from - last.0).seconds(t.rate) >= CLOSE) {
            found.extend(choppy(&run));
            run.clear();
        }
        run.push((pair[1].from, pair[1].id));
    }
    found.extend(choppy(&run));

    for placed in &layout.items {
        let item = &t.items[placed.index];
        if matches!(item.what, What::Text { .. }) && (placed.to - placed.from).seconds(t.rate) < SHORTEST_TEXT {
            let message = "This text is gone before it can be read.".to_string();
            found.push(Warning { at: placed.from, to: placed.to, kind: WarningKind::ShortText, message, clip: None, item: Some(item.id) });
        }
    }
    let captioned = |c: &&Clip| c.media().and_then(|m| library.facts.get(&m)).and_then(|f| f.words_on_picture) == Some(true);
    if t.captions.on
        && let Some(clip) = t.main.iter().filter(|c| c.is_live()).find(captioned)
    {
        let message = "This video already has words on the picture. Turn captions off?".to_string();
        found.push(Warning { at: Frames::ZERO, to: layout.length, kind: WarningKind::TwiceCaptioned, message, clip: Some(clip.id), item: None });
    }
    found
}

fn choppy(run: &[(Frames, ClipId)]) -> Option<Warning> {
    let (first, last) = (run.first()?, run.last()?);
    let message = format!("{} cuts close together. May feel choppy.", run.len());
    (run.len() >= 3).then(|| Warning { at: first.0, to: last.0, kind: WarningKind::Choppy, message, clip: Some(first.1), item: None })
}
