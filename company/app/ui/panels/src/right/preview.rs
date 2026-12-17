use editor_ui_kit::{Icon, IconButton, times::exact};
use editor_ui_player::{Stage, play_or_pause};
use editor_ui_state::editor;
use leptos::prelude::*;

/// For the interface engineer: the frame around the picture. The picture inside `Stage` is not yours.
#[component]
pub fn Preview() -> impl IntoView {
    let e = editor();
    let empty = move || e.project.read().media.is_empty();
    let time = move || exact(e.playhead.get(), e.timeline.read().rate);
    let length = move || exact(e.layout.read().length, e.timeline.read().rate);
    view! {
        <main id="preview">
            <div id="view">
                <div id="stage" style="inset: 28px 40px">
                    <Stage/>
                    <Show when=empty>
                        <div id="nothing"><b>"Drop a video here"</b><span>"Video, pictures or sound. Ctrl+V pastes."</span></div>
                    </Show>
                </div>
            </div>
            <div id="play">
                <div class="time">{time}<span>"/ " {length}</span></div>
                <div class="mid">
                    <IconButton icon=Icon::Play title="Play (Space)" disabled=Signal::derive(empty) on_click=play_or_pause/>
                </div>
                <div class="end"></div>
            </div>
        </main>
    }
}
