//! What keys, buttons and menus do to the timeline. The panels use these too, so every way to do a
//! thing does the same thing.

use editor_core::Command;
use editor_ui_state::editor;
use leptos::prelude::*;

/// Split the Main clip under the playhead. For the timeline engineer: all chosen clips, as in UX.md 7.4.
pub fn split() {
    let e = editor();
    let t = e.timeline.get_untracked();
    let Some((clip, at)) = e
        .layout
        .read_untracked()
        .footage_at(&t, e.playhead.get_untracked())
    else {
        return;
    };
    e.edit("Split", vec![Command::Split { clip, at }]);
}
