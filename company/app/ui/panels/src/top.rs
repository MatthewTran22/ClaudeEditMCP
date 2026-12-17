use editor_messages::{Request, SaveState};
use editor_ui_kit::{Icon, IconButton};
use editor_ui_state::editor;
use leptos::prelude::*;

/// For the interface engineer: menus, History, the Claude slot and the export window are missing.
#[component]
pub fn TopBar() -> impl IntoView {
    let e = editor();
    let history = e.history;
    let nothing_to_undo = move || history.with(|h| !h.steps.iter().any(|s| s.number <= h.now));
    let nothing_to_redo = move || history.with(|h| !h.steps.iter().any(|s| s.number > h.now));
    let saved = move || match e.saved.get() {
        _ if !e.connected.get() => "Connecting".to_string(),
        SaveState::Saved => "Saved".to_string(),
        SaveState::Saving => "Saving".to_string(),
        SaveState::Failed { .. } => "Not saved".to_string(),
    };
    view! {
        <header id="top">
            <button class="b project"><span>{move || e.project.read().name.clone()}</span></button>
            <i class="sep"></i>
            <IconButton icon=Icon::Undo title="Undo (Ctrl+Z)" disabled=Signal::derive(nothing_to_undo) on_click=move || e.send(Request::Undo)/>
            <IconButton icon=Icon::Redo title="Redo (Ctrl+Shift+Z)" disabled=Signal::derive(nothing_to_redo) on_click=move || e.send(Request::Redo)/>
            <span class="saved push">{saved}</span>
            <button class="b main" disabled=move || e.layout.read().length.0 == 0>"Export"</button>
        </header>
    }
}
