//! Right-click menus. One `Menus` for a part of the page, one `MenuLayer` drawn once; anyone with the
//! `Menus` can open a menu at the mouse. Keys: arrows, Home, End, Enter, Esc. Esc gives the focus back.

use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

/// One row of a menu.
#[derive(Clone)]
pub enum Entry {
    Item {
        label: String,
        /// Written at the right: "Ctrl+C".
        key: Option<String>,
        disabled: bool,
        on_pick: Callback<()>,
    },
    Line,
    /// A sentence that explains why something is not offered.
    Say(String),
}

impl Entry {
    pub fn item(label: &str, on_pick: impl Fn() + Send + Sync + 'static) -> Entry {
        Entry::Item {
            label: label.to_string(),
            key: None,
            disabled: false,
            on_pick: Callback::new(move |()| on_pick()),
        }
    }

    pub fn key(mut self, text: &str) -> Entry {
        if let Entry::Item { key, .. } = &mut self {
            *key = Some(text.to_string());
        }
        self
    }

    pub fn disabled_if(mut self, yes: bool) -> Entry {
        if let Entry::Item { disabled, .. } = &mut self {
            *disabled = yes;
        }
        self
    }
}

#[derive(Clone)]
struct Open {
    x: f64,
    y: f64,
    entries: Vec<Entry>,
}

/// The menu that may be open in one part of the page.
#[derive(Clone, Copy)]
pub struct Menus {
    open: RwSignal<Option<Open>>,
}

impl Menus {
    pub fn new() -> Menus {
        Menus {
            open: RwSignal::new(None),
        }
    }

    /// Open at a place of the window, in page pixels. It moves in by itself if it would stick out.
    pub fn open_at(self, x: f64, y: f64, entries: Vec<Entry>) {
        self.open.set(Some(Open { x, y, entries }));
    }

    /// For `on:contextmenu`: opens at the mouse and stops the browser's own menu.
    pub fn open_for(self, e: &web_sys::MouseEvent, entries: Vec<Entry>) {
        e.prevent_default();
        e.stop_propagation();
        self.open_at(f64::from(e.client_x()), f64::from(e.client_y()), entries);
    }

    pub fn close(self) {
        self.open.set(None);
    }

    pub fn is_open(self) -> bool {
        self.open.read_untracked().is_some()
    }
}

impl Default for Menus {
    fn default() -> Self {
        Menus::new()
    }
}

/// Which row the arrow key lands on: wraps round, `None` means nothing is focused yet.
pub fn step(count: usize, current: Option<usize>, delta: i32) -> usize {
    match current {
        None if delta < 0 => count.saturating_sub(1),
        None => 0,
        Some(i) => (i as i32 + delta).rem_euclid(count.max(1) as i32) as usize,
    }
}

fn buttons(menu: &web_sys::HtmlElement) -> Vec<web_sys::HtmlElement> {
    let Ok(all) = menu.query_selector_all("button:not([disabled])") else {
        return Vec::new();
    };
    (0..all.length())
        .filter_map(|i| all.item(i)?.dyn_into().ok())
        .collect()
}

fn active_element() -> Option<web_sys::HtmlElement> {
    web_sys::window()?
        .document()?
        .active_element()?
        .dyn_into()
        .ok()
}

/// Draw this once, anywhere inside the part of the page that owns the `Menus`.
#[component]
pub fn MenuLayer(menus: Menus) -> impl IntoView {
    let node = NodeRef::<leptos::html::Div>::new();
    // Where the focus was before, so that Esc can put it back.
    let before = StoredValue::new_local(None::<web_sys::HtmlElement>);
    let was_open = StoredValue::new(false);

    // Put the menu where it was asked for, keep it inside the window, and focus its first row.
    Effect::new(move |_| {
        let Some(open) = menus.open.get() else {
            // Closed by a pick or Esc: the focus goes back to where it was.
            if was_open.get_value()
                && let Some(back) = before.get_value()
            {
                let _ = back.focus();
            }
            was_open.set_value(false);
            return;
        };
        let Some(el) = node.get() else { return };
        let (width, height) = web_sys::window().map_or((1e9, 1e9), |w| {
            (
                w.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1e9),
                w.inner_height()
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1e9),
            )
        });
        let rect = el.get_bounding_client_rect();
        let x = open.x.min(width - rect.width() - 4.0).max(4.0);
        let y = open.y.min(height - rect.height() - 4.0).max(4.0);
        let style = web_sys::HtmlElement::style(&el);
        let _ = style.set_property("left", &format!("{x}px"));
        let _ = style.set_property("top", &format!("{y}px"));
        if !was_open.get_value() {
            was_open.set_value(true);
            before.set_value(active_element());
            if let Some(first) = buttons(&el).first() {
                let _ = first.focus();
            }
        }
    });

    window_event_listener(ev::pointerdown, move |e| {
        let inside = node.get_untracked().is_some_and(|menu| {
            e.target()
                .and_then(|t| t.dyn_into::<web_sys::Node>().ok())
                .is_some_and(|t| menu.contains(Some(&t)))
        });
        if menus.is_open() && !inside {
            menus.close();
        }
    });
    window_event_listener(ev::resize, move |_| menus.close());
    window_event_listener(ev::blur, move |_| menus.close());

    let on_key = move |e: web_sys::KeyboardEvent| {
        let Some(menu) = node.get_untracked() else {
            return;
        };
        let rows = buttons(&menu);
        let current = active_element().and_then(|a| rows.iter().position(|r| *r == a));
        let go = |i: usize| {
            if let Some(row) = rows.get(i) {
                let _ = row.focus();
            }
        };
        match e.key().as_str() {
            "ArrowDown" => go(step(rows.len(), current, 1)),
            "ArrowUp" => go(step(rows.len(), current, -1)),
            "Home" => go(0),
            "End" => go(rows.len().saturating_sub(1)),
            "Escape" => menus.close(),
            "Tab" => menus.close(),
            _ => return,
        }
        e.prevent_default();
        e.stop_propagation();
    };

    view! {
        <Show when=move || menus.open.read().is_some()>
            <div class="menu" role="menu" node_ref=node on:keydown=on_key on:contextmenu=|e| e.prevent_default()>
                {move || {
                    menus.open.get().map(|open| open.entries.into_iter().map(|entry| match entry {
                        Entry::Line => view! { <hr/> }.into_any(),
                        Entry::Say(text) => view! { <div class="say">{text}</div> }.into_any(),
                        Entry::Item { label, key, disabled, on_pick } => view! {
                            <button role="menuitem" disabled=disabled on:click=move |_| {
                                menus.close();
                                on_pick.run(());
                            }>
                                <span>{label}</span>
                                {key.map(|k| view! { <kbd>{k}</kbd> })}
                            </button>
                        }.into_any(),
                    }).collect_view())
                }}
            </div>
        </Show>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_wrap_round_and_start_at_the_right_end() {
        assert_eq!(step(4, None, 1), 0);
        assert_eq!(step(4, None, -1), 3);
        assert_eq!(step(4, Some(3), 1), 0);
        assert_eq!(step(4, Some(0), -1), 3);
        assert_eq!(step(0, None, -1), 0);
    }
}
