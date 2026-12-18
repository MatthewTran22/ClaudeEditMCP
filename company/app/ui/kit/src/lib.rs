//! What every part of the interface shares. `base.css` beside this crate holds the colours, sizes and
//! buttons from DESIGN.md.

mod fields;
mod icons;
mod menu;
pub mod number;
pub mod times;
mod window;

use leptos::prelude::*;
use wasm_bindgen::JsCast;

pub use fields::{Choice, Dropdown, Live, Row, Slider, SliderRow, TickBox, ValueField};
pub use icons::{Icon, Picture};
pub use menu::{Entry, MenuLayer, Menus, step as menu_step};
pub use window::Window;

/// A listener on the window that goes away with the part of the page that made it. Leptos'
/// `window_event_listener` alone never removes it: every field the Details panel made left a listener
/// and everything it captured behind, for good (216 `keydown` listeners after 50 edits).
pub fn on_window<E>(event: E, cb: impl Fn(E::EventType) + 'static)
where
    E: leptos::tachys::html::event::EventDescriptor + 'static,
    E::EventType: wasm_bindgen::JsCast,
{
    let handle = window_event_listener(event, cb);
    on_cleanup(move || handle.remove());
}

/// Whether a key goes to a field the person types in. Then letters and Space are theirs, not the
/// editor's.
pub fn typing(ev: &web_sys::KeyboardEvent) -> bool {
    ev.target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok())
        .is_some_and(|el| {
            matches!(el.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
                || el.is_content_editable()
        })
}

/// A small button with only a picture. It always says its name and key when the mouse rests on it.
#[component]
pub fn IconButton(
    icon: Icon,
    /// "Undo (Ctrl+Z)"
    #[prop(into)]
    title: Signal<String>,
    #[prop(into, default = false.into())] disabled: Signal<bool>,
    /// For switches such as Snap.
    #[prop(into, optional)]
    pressed: Option<Signal<bool>>,
    on_click: impl Fn() + 'static,
) -> impl IntoView {
    view! {
        <button
            class="b icon"
            title=move || title.get()
            aria-label=move || title.get()
            aria-pressed=move || pressed.map(|p| p.get().to_string())
            disabled=move || disabled.get()
            on:click=move |_| on_click()
        >
            <Picture icon=icon/>
        </button>
    }
}

/// The plain wedge that marks what Claude changed.
#[component]
pub fn ClaudeMark(#[prop(into, default = "mark".into())] class: Signal<String>) -> impl IntoView {
    view! { <i class=move || class.get()></i> }
}
