//! The lower half of the window.

pub mod actions;

use editor_ui_kit::{Icon, IconButton, Picture};
use editor_ui_state::editor;
use leptos::prelude::*;

/// For the timeline engineer: an empty shell with the right sizes.
#[component]
pub fn TimelinePart() -> impl IntoView {
    let e = editor();
    let lanes = [
        ("Text", "text"),
        ("Overlay", "overlay"),
        ("Main", "main"),
        ("Music", "music"),
        ("Sound effects", "sfx"),
    ];
    let edits = move || {
        e.project
            .get()
            .timelines
            .iter()
            .map(|t| (t.id, t.name.clone()))
            .collect::<Vec<_>>()
    };
    let empty = move || e.timeline.read().main.is_empty();
    view! {
        <section id="time">
            <div id="edits" role="tablist">
                <For each=edits key=|(id, name)| (*id, name.clone()) let((id, name))>
                    <button class="edit" role="tab" aria-selected=move || (e.open_timeline.get() == id).to_string() on:click=move |_| e.open_timeline.set(id)>
                        <span class="n">{name}</span>
                    </button>
                </For>
            </div>
            <div id="tools">
                <button class="b" title="Split (Ctrl+B)" disabled=empty on:click=move |_| actions::split()><Picture icon=Icon::Split/><span>"Split"</span></button>
                <span id="note">{move || e.notice.get().map(|(text, _)| text)}</span>
                <IconButton icon=Icon::Snap title="Snap (N)" pressed=e.snap on_click=move || e.snap.update(|s| *s = !*s)/>
            </div>
            <div id="ruler" class="line"><div class="head"></div><div class="body"></div></div>
            <div id="lanes">
                {lanes.map(|(name, lane)| view! {
                    <div class="lane" data-lane=lane style=format!("--h: var(--lane-{lane})")>
                        <div class="head"><span class="n">{name}</span></div>
                        <div class="body">
                            <Show when=move || lane == "main" && empty()><div class="first">"Your video goes here"</div></Show>
                        </div>
                    </div>
                }).collect_view()}
            </div>
        </section>
    }
}
