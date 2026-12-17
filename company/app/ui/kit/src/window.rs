//! A window over the editor, for the questions and settings that need an answer. The editor behind it
//! is darkened and cannot be reached: Tab stays inside, Esc closes.

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::{Icon, IconButton};

const REACHABLE: &str = "button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex=\"-1\"])";

fn reachable(window: &web_sys::HtmlElement) -> Vec<web_sys::HtmlElement> {
    let Ok(all) = window.query_selector_all(REACHABLE) else {
        return Vec::new();
    };
    (0..all.length())
        .filter_map(|i| all.item(i)?.dyn_into().ok())
        .collect()
}

/// Which of `count` things Tab lands on, going round: `None` means nothing inside has the focus.
pub fn tab_to(count: usize, current: Option<usize>, backwards: bool) -> usize {
    crate::menu::step(count, current, if backwards { -1 } else { 1 })
}

/// The first thing inside gets the focus, and the editor gets it back when this closes.
#[component]
pub fn Window(
    #[prop(into)] title: String,
    on_close: Callback<()>,
    children: Children,
) -> impl IntoView {
    let node = NodeRef::<leptos::html::Div>::new();
    let before = StoredValue::new_local(
        web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.active_element())
            .and_then(|a| a.dyn_into::<web_sys::HtmlElement>().ok()),
    );
    Effect::new(move |_| {
        if let Some(window) = node.get() {
            // Past the close button: the thing a person came here to answer.
            let things = reachable(&window);
            if let Some(first) = things.get(1).or(things.first()) {
                let _ = first.focus();
            }
        }
    });
    on_cleanup(move || {
        if let Some(back) = before.try_get_value().flatten() {
            let _ = back.focus();
        }
    });
    let on_key = move |e: web_sys::KeyboardEvent| match e.key().as_str() {
        "Escape" => {
            e.prevent_default();
            e.stop_propagation();
            on_close.run(());
        }
        "Tab" => {
            let Some(window) = node.get_untracked() else {
                return;
            };
            let things = reachable(&window);
            let active = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.active_element());
            let current = active.and_then(|a| things.iter().position(|t| **t == a));
            if let Some(next) = things.get(tab_to(things.len(), current, e.shift_key())) {
                e.prevent_default();
                let _ = next.focus();
            }
        }
        // The editor behind must not hear Space, Delete or letters meant for this window.
        _ => e.stop_propagation(),
    };
    let name = title.clone();
    view! {
        <div class="shade" on:keydown=on_key>
            <div class="window" role="dialog" aria-modal="true" aria-label=name node_ref=node>
                <header>
                    <span>{title}</span>
                    <IconButton icon=Icon::Close title="Close (Esc)" on_click=move || on_close.run(())/>
                </header>
                {children()}
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_goes_round_inside_the_window() {
        assert_eq!(tab_to(3, Some(2), false), 0);
        assert_eq!(tab_to(3, Some(0), true), 2);
        assert_eq!(tab_to(3, None, false), 0);
        assert_eq!(tab_to(3, None, true), 2);
    }
}
