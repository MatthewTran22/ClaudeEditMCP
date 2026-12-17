//! The picture itself. `Stage` fills the box the preview gives it and shows `layers_at` the playhead.
//! While playing it moves `Editor::playhead`; the sound is the clock.

use editor_ui_state::editor;
use leptos::prelude::*;

/// For the playback engineer. The box is black for now.
#[component]
pub fn Stage() -> impl IntoView {
    view! { <div class="clipbox"><div id="pic"></div><div id="overs"></div></div> }
}

/// Space, and the Play button.
pub fn play_or_pause() {
    let e = editor();
    let playing = !e.playing.get_untracked();
    e.play_speed.set(1.0);
    e.play_until.set(None);
    // Play at the very end starts again from the beginning.
    if playing && e.playhead.get_untracked() >= e.layout.read_untracked().length {
        e.seek(Default::default());
    }
    e.playing.set(playing);
}
