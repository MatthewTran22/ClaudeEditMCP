//! Carrying something from the left panel to the timeline or the preview with the mouse. The panel only
//! picks it up (`Editor::carrying`) and draws a small label beside the mouse; whoever it is dropped on
//! takes it and clears it. If nobody did, it is cleared just after the mouse is let go.

use editor_ui_state::{Carried, editor};
use leptos::ev;
use leptos::prelude::*;

/// Mouse moves of this many pixels or less are a click, not the start of a carry.
const FROM: f64 = 5.0;

#[derive(Clone, Copy)]
pub struct Carry {
    armed: StoredValue<Option<(f64, f64, Carried, String)>>,
    label: RwSignal<Option<(f64, f64, String)>>,
}

impl Carry {
    /// The mouse went down on something that can be carried. Carrying starts when it has moved a little.
    pub fn arm(self, down: &web_sys::PointerEvent, what: Carried, label: String) {
        if down.button() == 0 {
            self.armed.set_value(Some((
                f64::from(down.client_x()),
                f64::from(down.client_y()),
                what,
                label,
            )));
        }
    }

    /// For a click handler: the mouse was let go after a carry, which is not a click.
    pub fn was_carrying(self) -> bool {
        editor().carrying.get_untracked().is_some()
    }
}

/// Make the `Carry` for the left panel and listen to the mouse for it, once.
pub fn start() -> Carry {
    let e = editor();
    let carry = Carry {
        armed: StoredValue::new(None),
        label: RwSignal::new(None),
    };
    provide_context(carry);

    window_event_listener(ev::pointermove, move |m| {
        let Some((x, y, what, text)) = carry.armed.get_value() else {
            return;
        };
        let (mx, my) = (f64::from(m.client_x()), f64::from(m.client_y()));
        if m.buttons() & 1 == 0 {
            carry.armed.set_value(None);
            return;
        }
        if e.carrying.get_untracked().is_none() && (mx - x).hypot(my - y) < FROM {
            return;
        }
        if e.carrying.get_untracked().is_none() {
            e.carrying.set(Some(what));
        }
        carry.label.set(Some((mx, my, text)));
    });
    let drop_it = move || {
        carry.armed.set_value(None);
        carry.label.set(None);
        // After the part under the mouse has had its say.
        leptos::task::spawn_local(async move {
            gloo_timers::future::TimeoutFuture::new(0).await;
            e.carrying.set(None);
        });
    };
    window_event_listener(ev::pointerup, move |_| {
        if carry.armed.get_value().is_some() || carry.label.get_untracked().is_some() {
            drop_it();
        }
    });
    window_event_listener(ev::keydown, move |k| {
        if k.key() == "Escape" && carry.label.get_untracked().is_some() {
            carry.armed.set_value(None);
            carry.label.set(None);
            e.carrying.set(None);
        }
    });
    carry
}

/// The label beside the mouse.
#[component]
pub fn Ghost(carry: Carry) -> impl IntoView {
    view! {
        <Show when=move || carry.label.read().is_some()>
            {move || carry.label.get().map(|(x, y, text)| view! {
                <div class="ghost" style=format!("left:{}px;top:{}px", x + 12.0, y + 8.0)>{text}</div>
            })}
        </Show>
    }
}
