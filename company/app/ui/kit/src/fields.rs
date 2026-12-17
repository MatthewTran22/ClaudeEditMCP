//! The small controls every panel uses. They only report what the person did, in the order a drag
//! needs: `on_start`, `on_move` while the hand moves, `on_done` once with the final value, or
//! `on_cancel` on Esc. A single key press or typed number is just `on_done`. So a caller that shows a
//! drag with `Editor::preview_drag` and ends it with `Editor::finish_drag` makes one undo step.
//!
//! All of them can be reached and changed with the keyboard.

use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::number;

/// The value shown while the hand is on the control, so that it follows the hand even before the
/// project does.
pub type Live = RwSignal<Option<f64>>;

/// How far the mouse must move before a press on a number field is a drag and not a click.
const DRAG_FROM: f64 = 3.0;

struct Press {
    x: f64,
    from: f64,
    moved: bool,
    cancelled: bool,
}

/// A number that is dragged sideways, typed over, or put back with a double-click.
#[component]
pub fn ValueField(
    #[prop(into)] value: Signal<f64>,
    min: f64,
    max: f64,
    step: f64,
    /// Written after the number, as it is shown: "%", " s", "x".
    #[prop(default = "")]
    unit: &'static str,
    /// What a double-click puts back.
    default: f64,
    /// For screen readers and the tooltip.
    #[prop(into)]
    label: String,
    #[prop(optional)] live: Option<Live>,
    #[prop(optional, into)] on_start: Option<Callback<()>>,
    #[prop(optional, into)] on_move: Option<Callback<f64>>,
    #[prop(into)] on_done: Callback<f64>,
    #[prop(optional, into)] on_cancel: Option<Callback<()>>,
) -> impl IntoView {
    let live = live.unwrap_or_else(|| RwSignal::new(None));
    let input = NodeRef::<leptos::html::Input>::new();
    let typing = RwSignal::new(false);
    let press = StoredValue::new(None::<Press>);
    let escaped = StoredValue::new(false);
    let now = move || live.get().unwrap_or_else(|| value.get());
    let shown = move || number::show(now(), step, unit);

    // The text follows the value, except while the person is typing over it.
    Effect::new(move |_| {
        let text = shown();
        if !typing.get_untracked()
            && let Some(field) = input.get()
        {
            field.set_value(&text);
        }
    });

    let finish = move |v: f64| {
        let v = number::snap(v, min, max, step);
        if (v - value.get_untracked()).abs() > 1e-9 {
            on_done.run(v);
        }
    };

    window_event_listener(ev::keydown, move |e| {
        if e.key() != "Escape" {
            return;
        }
        let dragging = press.with_value(|p| p.as_ref().is_some_and(|p| p.moved && !p.cancelled));
        if dragging {
            press.update_value(|p| {
                if let Some(p) = p {
                    p.cancelled = true;
                }
            });
            live.set(None);
            if let Some(cancel) = on_cancel {
                cancel.run(());
            }
        }
    });

    view! {
        <input
            class="value"
            node_ref=input
            title=label.clone()
            aria-label=label
            role="spinbutton"
            aria-valuemin=min
            aria-valuemax=max
            aria-valuenow=now
            on:pointerdown=move |e: web_sys::PointerEvent| {
                if typing.get_untracked() || e.button() != 0 {
                    return;
                }
                // Without this the field would be focused at once and a drag would select text.
                e.prevent_default();
                if let Some(el) = e.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                    let _ = el.set_pointer_capture(e.pointer_id());
                }
                press.set_value(Some(Press {
                    x: f64::from(e.client_x()),
                    from: value.get_untracked(),
                    moved: false,
                    cancelled: false,
                }));
            }
            on:pointermove=move |e: web_sys::PointerEvent| {
                let Some((x, from, moved, cancelled)) = press.with_value(|p| p.as_ref().map(|p| (p.x, p.from, p.moved, p.cancelled))) else {
                    return;
                };
                let pixels = f64::from(e.client_x()) - x;
                if cancelled || (!moved && pixels.abs() < DRAG_FROM) {
                    return;
                }
                if !moved {
                    press.update_value(|p| if let Some(p) = p { p.moved = true });
                    if let Some(start) = on_start {
                        start.run(());
                    }
                }
                let v = number::dragged(from, pixels, min, max, step, e.shift_key());
                live.set(Some(v));
                if let Some(moving) = on_move {
                    moving.run(v);
                }
            }
            on:pointerup=move |_| {
                let Some(p) = press.try_update_value(|p| p.take()).flatten() else {
                    return;
                };
                if p.cancelled {
                    return;
                }
                if p.moved {
                    if let Some(v) = live.get_untracked() {
                        on_done.run(v);
                    }
                    live.set(None);
                } else if let Some(field) = input.get_untracked() {
                    let _ = field.focus();
                }
            }
            on:focus=move |_| {
                typing.set(true);
                if let Some(field) = input.get_untracked() {
                    field.select();
                }
            }
            on:blur=move |_| {
                typing.set(false);
                let field = input.get_untracked();
                let typed = field.as_ref().and_then(|f| number::read(&f.value(), unit));
                if !escaped.get_value()
                    && let Some(v) = typed
                {
                    finish(v);
                }
                escaped.set_value(false);
                // Show the real value again, whatever was typed.
                if let Some(field) = field {
                    field.set_value(&shown());
                }
            }
            on:keydown=move |e: web_sys::KeyboardEvent| {
                let Some(field) = input.get_untracked() else { return };
                match e.key().as_str() {
                    "Enter" => {
                        let _ = field.blur();
                    }
                    "Escape" => {
                        escaped.set_value(true);
                        let _ = field.blur();
                    }
                    "ArrowUp" | "ArrowDown" => {
                        e.prevent_default();
                        let sign = if e.key() == "ArrowUp" { 1.0 } else { -1.0 };
                        let by = if e.shift_key() { step * 10.0 } else { step };
                        let current = number::read(&field.value(), unit).unwrap_or_else(|| value.get_untracked());
                        let v = number::snap(current + sign * by, min, max, step);
                        field.set_value(&number::show(v, step, unit));
                        field.select();
                        finish(v);
                    }
                    _ => {}
                }
            }
            on:dblclick=move |_| {
                finish(default);
                if let Some(field) = input.get_untracked() {
                    let _ = field.blur();
                }
            }
        />
    }
}

/// A slider. Native, so the arrow keys, Home, End and Page keys work.
#[component]
pub fn Slider(
    #[prop(into)] value: Signal<f64>,
    min: f64,
    max: f64,
    step: f64,
    default: f64,
    #[prop(into)] label: String,
    #[prop(optional)] live: Option<Live>,
    #[prop(optional, into)] on_start: Option<Callback<()>>,
    #[prop(optional, into)] on_move: Option<Callback<f64>>,
    #[prop(into)] on_done: Callback<f64>,
    #[prop(optional, into)] on_cancel: Option<Callback<()>>,
) -> impl IntoView {
    let live = live.unwrap_or_else(|| RwSignal::new(None));
    let started = StoredValue::new(false);
    // After Esc, the browser still reports the release of the handle as a change.
    let cancelled = StoredValue::new(false);
    let now = move || live.get().unwrap_or_else(|| value.get());
    let at = move || (now() - min) / (max - min).max(f64::EPSILON) * 100.0;

    window_event_listener(ev::keydown, move |e| {
        if e.key() == "Escape" && started.get_value() {
            started.set_value(false);
            cancelled.set_value(true);
            live.set(None);
            if let Some(cancel) = on_cancel {
                cancel.run(());
            }
        }
    });
    let read = |e: &web_sys::Event| {
        e.target()
            .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
            .and_then(|i| i.value().parse::<f64>().ok())
    };

    view! {
        <input
            type="range"
            aria-label=label
            min=min
            max=max
            step=step
            style=move || format!("--at:{:.2}%", at())
            on:input=move |e| {
                let Some(v) = read(&e) else { return };
                cancelled.set_value(false);
                if !started.get_value() {
                    started.set_value(true);
                    if let Some(start) = on_start {
                        start.run(());
                    }
                }
                live.set(Some(v));
                if let Some(moving) = on_move {
                    moving.run(v);
                }
            }
            on:change=move |e| {
                if cancelled.get_value() {
                    cancelled.set_value(false);
                    return;
                }
                let Some(v) = read(&e) else { return };
                started.set_value(false);
                on_done.run(v);
                live.set(None);
            }
            on:dblclick=move |_| on_done.run(default)
            prop:value=now
        />
    }
}

/// A label, a slider and its number: one row of Details, and of the caption settings.
#[component]
pub fn SliderRow(
    #[prop(into)] label: String,
    #[prop(into)] value: Signal<f64>,
    min: f64,
    max: f64,
    step: f64,
    #[prop(default = "")] unit: &'static str,
    default: f64,
    #[prop(optional, into)] on_start: Option<Callback<()>>,
    #[prop(optional, into)] on_move: Option<Callback<f64>>,
    #[prop(into)] on_done: Callback<f64>,
    #[prop(optional, into)] on_cancel: Option<Callback<()>>,
) -> impl IntoView {
    let live: Live = RwSignal::new(None);
    let on_start = on_start.unwrap_or_else(|| Callback::new(|()| {}));
    let on_move = on_move.unwrap_or_else(|| Callback::new(|_| {}));
    let on_cancel = on_cancel.unwrap_or_else(|| Callback::new(|()| {}));
    view! {
        <div class="row">
            <label>{label.clone()}</label>
            <Slider value min max step default label=label.clone() live on_start on_move on_done on_cancel/>
            <ValueField value min max step unit default label live on_start on_move on_done on_cancel/>
        </div>
    }
}

/// A row of Details with something other than a slider in it: the control takes the rest of the row.
#[component]
pub fn Row(#[prop(into)] label: String, children: Children) -> impl IntoView {
    view! {
        <div class="row">
            <label>{label}</label>
            <div class="wide">{children()}</div>
        </div>
    }
}

/// A drop-down. The list is the system's own, so it works with the keyboard and a screen reader.
#[component]
pub fn Dropdown(
    /// (what is shown, what is reported)
    options: Vec<(String, String)>,
    #[prop(into)] value: Signal<String>,
    #[prop(into)] label: String,
    #[prop(into)] on_pick: Callback<String>,
) -> impl IntoView {
    let options = StoredValue::new(options);
    view! {
        <select
            aria-label=label
            on:change=move |e| {
                let picked = e
                    .target()
                    .and_then(|t| t.dyn_into::<web_sys::HtmlSelectElement>().ok())
                    .map(|s| s.value());
                if let Some(v) = picked {
                    on_pick.run(v);
                }
            }
        >
            {options.get_value().into_iter().map(|(shown, v)| {
                let mine = v.clone();
                view! { <option value=v selected=move || value.get() == mine>{shown}</option> }
            }).collect_view()}
        </select>
    }
}

/// Two to four choices side by side. Left and Right move between them.
#[component]
pub fn Choice(
    options: Vec<(String, String)>,
    #[prop(into)] value: Signal<String>,
    #[prop(into)] label: String,
    #[prop(into)] on_pick: Callback<String>,
) -> impl IntoView {
    let all = StoredValue::new(options.clone());
    let on_key = move |e: web_sys::KeyboardEvent| {
        let delta = match e.key().as_str() {
            "ArrowLeft" | "ArrowUp" => -1,
            "ArrowRight" | "ArrowDown" => 1,
            _ => return,
        };
        e.prevent_default();
        let options = all.get_value();
        let at = options
            .iter()
            .position(|(_, v)| *v == value.get_untracked());
        let next = crate::menu::step(options.len(), at, delta);
        on_pick.run(options[next].1.clone());
        // The buttons are the same ones after the change, so the focus can move now.
        let buttons = e
            .current_target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .map(|group| group.children());
        if let Some(button) = buttons
            .and_then(|b| b.item(next as u32))
            .and_then(|b| b.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = button.focus();
        }
    };
    view! {
        <div class="choice" role="group" aria-label=label on:keydown=on_key>
            {options.into_iter().map(|(shown, v)| {
                let (on, tab, pick) = (v.clone(), v.clone(), v);
                view! {
                    <button
                        aria-pressed=move || (value.get() == on).to_string()
                        tabindex=move || if value.get() == tab { "0" } else { "-1" }
                        on:click=move |_| on_pick.run(pick.clone())
                    >{shown}</button>
                }
            }).collect_view()}
        </div>
    }
}

/// A tick box.
#[component]
pub fn TickBox(
    #[prop(into)] checked: Signal<bool>,
    #[prop(into)] label: String,
    #[prop(into)] on_change: Callback<bool>,
) -> impl IntoView {
    view! {
        <input
            type="checkbox"
            class="check"
            aria-label=label
            prop:checked=move || checked.get()
            on:change=move |e| {
                let on = e
                    .target()
                    .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
                    .is_some_and(|i| i.checked());
                on_change.run(on);
            }
        />
    }
}
