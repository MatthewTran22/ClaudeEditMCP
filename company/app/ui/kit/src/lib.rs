//! What every part of the interface shares. `base.css` beside this crate holds the colours, sizes and
//! buttons from DESIGN.md.

mod fields;
mod icons;
mod menu;
pub mod number;
pub mod times;
mod window;

use leptos::prelude::*;

pub use fields::{Choice, Dropdown, Live, Row, Slider, SliderRow, TickBox, ValueField};
pub use icons::{Icon, Picture};
pub use menu::{Entry, MenuLayer, Menus, step as menu_step};
pub use window::Window;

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
