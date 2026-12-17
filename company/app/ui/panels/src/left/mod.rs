//! The left panel: Media, Words, Text, Effects, and the line for background work at the bottom.

mod carry;
mod effects;
mod job;
mod media;
mod rows;
mod say;
mod size;
mod text;
mod words;

use editor_core::Command;
use editor_ui_kit::{MenuLayer, Menus};
use editor_ui_state::{LeftTab, editor};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// What the tabs of the left panel share.
#[derive(Clone, Copy)]
pub(crate) struct Local {
    pub menus: Menus,
    pub carry: carry::Carry,
    /// Words: the whole file and not only this edit, and which file.
    pub whole: RwSignal<bool>,
    pub file: RwSignal<Option<editor_core::MediaId>>,
}

#[component]
pub fn LeftPanel() -> impl IntoView {
    let e = editor();
    let local = Local {
        menus: Menus::new(),
        carry: carry::start(),
        whole: RwSignal::new(false),
        file: RwSignal::new(None),
    };
    provide_context(local);

    let tabs = [
        (LeftTab::Media, "Media"),
        (LeftTab::Words, "Words"),
        (LeftTab::Text, "Text"),
        (LeftTab::Effects, "Effects"),
    ];
    // Left and Right move between the tabs, as in any row of tabs.
    let on_key = move |k: web_sys::KeyboardEvent| {
        let delta = match k.key().as_str() {
            "ArrowLeft" => -1,
            "ArrowRight" => 1,
            _ => return,
        };
        k.prevent_default();
        let now = tabs
            .iter()
            .position(|(t, _)| *t == e.left_tab.get_untracked());
        let next = editor_ui_kit::menu_step(tabs.len(), now, delta);
        e.left_tab.set(tabs[next].0);
        let row = k
            .current_target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        if let Some(button) = row
            .and_then(|r| r.children().item(next as u32))
            .and_then(|b| b.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = button.focus();
        }
    };
    view! {
        <aside id="left" class="panel">
            <div class="tabs" role="tablist" on:keydown=on_key>
                {tabs.map(|(tab, name)| view! {
                    <button
                        role="tab"
                        aria-selected=move || (e.left_tab.get() == tab).to_string()
                        tabindex=move || if e.left_tab.get() == tab { "0" } else { "-1" }
                        on:click=move |_| e.left_tab.set(tab)
                    >{name}</button>
                }).collect_view()}
            </div>
            {move || match e.left_tab.get() {
                LeftTab::Media => view! { <media::MediaTab/> }.into_any(),
                LeftTab::Words => view! { <words::WordsTab/> }.into_any(),
                LeftTab::Text => view! { <text::TextTab/> }.into_any(),
                LeftTab::Effects => view! { <effects::EffectsTab/> }.into_any(),
            }}
            <job::JobLine/>
            <MenuLayer menus=local.menus/>
            <carry::Ghost carry=local.carry/>
        </aside>
    }
}

/// Do something to the edit, and choose what it made, so that its details are at hand.
pub(crate) fn add_and_choose(title: &str, commands: Vec<Command>) {
    editor().edit_and_choose(title.to_string(), commands);
}

/// For `on:focus` of a field: what is in it is chosen, so that typing replaces it.
pub(crate) fn select_all(ev: web_sys::FocusEvent) {
    if let Some(field) = ev
        .target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
    {
        field.select();
    }
}
