//! The lower half of the window: edits, tools, overview, ruler and lanes. The reel's clips and the raw
//! footage after them share the Main lane, as REEL.md says.

pub mod actions;
pub mod drag;
pub mod draw;
mod keys;
mod mouse;
pub mod remove;
pub mod ruler;
pub mod scene;
pub mod viewport;

use std::collections::HashMap;

use editor_core::{Command, LaneKind, LaneSettings};
use editor_ui_kit::times::clock;
use editor_ui_kit::{Icon, IconButton, MenuLayer, Menus, Picture};
use editor_ui_state::editor;
use leptos::html;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::HtmlCanvasElement;

use crate::draw::{Frame, Overlay};
use crate::mouse::Parts;
use crate::scene::Row;

thread_local! {
    /// Whether `Editor::landing` was last written here, so that it is cleared here and not for others.
    static LANDING_IS_OURS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Until the person zooms or scrolls by hand, the view keeps showing everything.
    pub static FITTED: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

fn lane_name(lane: LaneKind) -> (&'static str, &'static str, &'static str) {
    match lane {
        LaneKind::Captions => ("Captions", "captions", "captions"),
        LaneKind::Text => ("Text", "text", "text"),
        LaneKind::Overlay => ("Overlay", "overlay", "overlay"),
        LaneKind::Effects => ("Effects", "effects", "effects"),
        LaneKind::Main => ("Main", "main", "main"),
        LaneKind::Music => ("Music", "music", "music"),
        LaneKind::SoundEffects => ("Sound effects", "sfx", "sfx"),
    }
}

#[component]
pub fn TimelinePart() -> impl IntoView {
    let e = editor();
    let arrived = RwSignal::new(0u32);
    draw::ARRIVED.with(|a| *a.borrow_mut() = Some(arrived));
    let size = RwSignal::new(0u32);
    let overlay = RwSignal::new(Overlay::default());
    let menus = Menus::new();

    let scene = Memo::new(move |_| {
        e.project.with(|project| {
            scene::build(
                project,
                &e.timeline.get(),
                &e.layout.get(),
                &e.strip.get(),
                &e.marks.get(),
                &e.captions.get(),
            )
        })
    });
    let parts = Parts {
        scene,
        overlay,
        menus,
    };
    keys::install(parts);

    let lanes = Memo::new(move |_| {
        let t = e.timeline.get();
        let s = scene.read();
        let mut all = Vec::new();
        if t.captions.on && s.lanes.contains_key(&LaneKind::Captions) {
            all.push(LaneKind::Captions);
        }
        all.push(LaneKind::Text);
        all.push(LaneKind::Overlay);
        // Always there, so that its hint says what it is for when nothing is on it.
        all.push(LaneKind::Effects);
        all.extend([LaneKind::Main, LaneKind::Music, LaneKind::SoundEffects]);
        all
    });

    let edits = move || {
        e.project
            .get()
            .timelines
            .iter()
            .map(|t| {
                (
                    t.id,
                    t.name.clone(),
                    clock(editor_core::lay_out(t).length, t.rate),
                )
            })
            .collect::<Vec<_>>()
    };
    let empty = move || e.timeline.read().main.is_empty() && e.timeline.read().raw.is_empty();
    let has_slices = move || !scene.read().stretches.is_empty();

    // ---- Size, and Fit until the person takes over ----
    let ruler_body = NodeRef::<html::Div>::new();
    Effect::new(move |_| {
        let Some(body) = ruler_body.get() else { return };
        let watch = body.clone();
        let resized = Closure::<dyn FnMut()>::new(move || {
            let width = f64::from(watch.client_width());
            if width > 1.0 && (e.view.get_untracked().width - width).abs() >= 1.0 {
                e.view.update(|v| v.width = width);
                size.update(|n| *n += 1);
            }
        });
        if let Ok(observer) = web_sys::ResizeObserver::new(resized.as_ref().unchecked_ref()) {
            observer.observe(&body);
        }
        resized.forget();
    });
    // What there is to show: the reel's length and the raw footage left, and the width.
    let extent = Memo::new(move |_| {
        (
            e.layout.read().length,
            e.timeline.read().raw_left(),
            e.view.with(|v| v.width as i64),
            e.open_timeline.get(),
        )
    });
    Effect::new(move |_| {
        let _ = extent.get();
        if FITTED.with(std::cell::Cell::get) {
            let strip = e.strip.get_untracked();
            e.view.update(|v| *v = v.fit(&strip));
        }
    });
    // The view turns a page when the playhead leaves it, by playing or by a jump, unless it shows
    // everything anyway. Scrolling away by hand does not move the playhead, so it is left alone.
    Effect::new(move |_| {
        let at = head_place(e);
        if let Some(at) = at
            && !FITTED.with(std::cell::Cell::get)
        {
            let strip = e.strip.get_untracked();
            let view = e.view.get_untracked();
            let next = viewport::follow(&view, &strip, at);
            if next != view {
                e.view.set(next);
            }
        }
    });

    // ---- Files over the lanes: where they would land ----
    Effect::new(move |_| {
        let over = e.files_over.get();
        let landing = over.and_then(|spot| lane_under(spot.x, spot.y));
        match landing {
            Some((lane, x)) => {
                let place = e.view.get_untracked().place(x);
                let strip = e.strip.get_untracked();
                e.landing.set(Some(drag::landing(
                    lane,
                    place,
                    &strip,
                    e.open_timeline.get_untracked(),
                )));
                overlay.update(|o| o.catch = Some(place.clamp(0.0, strip.end())));
                LANDING_IS_OURS.with(|w| w.set(true));
            }
            None => {
                overlay.update(|o| o.catch = None);
                if LANDING_IS_OURS.with(|w| w.replace(false)) {
                    e.landing.set(None);
                }
            }
        }
    });

    // ---- Painting ----
    Effect::new(move |_| {
        let view = e.view.get();
        let strip = e.strip.get();
        let selection = e.selection.get();
        let statuses = e.media.get();
        let over = overlay.get();
        let t = e.timeline.get();
        let _ = (arrived.get(), size.get(), lanes.get());
        let small = web_sys::window()
            .and_then(|w| w.inner_width().ok())
            .and_then(|w| w.as_f64())
            .is_some_and(|w| w < 1280.0);
        scene.with(|scene| {
            let frame = Frame {
                scene,
                view,
                strip: &strip,
                selection: &selection,
                statuses: &statuses,
                overlay: &over,
                rate: t.rate,
                small,
            };
            paint(&frame);
        });
    });

    let head = move || {
        let view = e.view.get();
        head_place(e)
            .map(|place| view.x_of(place))
            .filter(|x| (0.0..=view.width).contains(x))
    };
    let now_text = move || {
        if let Some(raw) = e.raw_at.get() {
            return ruler::clock_seconds(raw.at.seconds());
        }
        clock(e.playhead.get(), e.timeline.read().rate)
    };
    let box_style = move || {
        let view = e.view.get();
        let now = e.strip.get();
        let fit = mouse::fit_strip(&now, &view);
        let fit_view = view.fit(&now);
        let (a, b) = (
            mouse::to_fit(&now, &fit, view.from.max(0.0)),
            mouse::to_fit(&now, &fit, view.place(view.width).min(now.end())),
        );
        let (left, right) = (fit_view.x_of(a), fit_view.x_of(b));
        format!(
            "left:{}px;width:{}px",
            left.max(0.0),
            (right - left).max(12.0)
        )
    };

    view! {
        <section id="time">
            <div id="edits" role="tablist">
                <For each=edits key=|edit| edit.clone() let((id, name, length))>
                    <button class="edit" role="tab" aria-selected=move || (e.open_timeline.get() == id).to_string() on:click=move |_| e.open_timeline.set(id)>
                        <span class="n">{name}</span>
                        {move || e.marks.read().counts.get(&id).copied().filter(|n| *n > 0).map(|n| view! {
                            <span class="touched"><i class="mark"></i>{n}</span>
                        })}
                        <span class="num">{length}</span>
                    </button>
                </For>
                <IconButton icon=Icon::Plus title="New edit" on_click=actions::new_edit/>
            </div>
            <div id="tools">
                <button class="b" data-do="split" title="Split (Ctrl+B)" disabled=empty on:click=move |_| actions::split()><Picture icon=Icon::Split/><span>"Split"</span></button>
                <button class="b" data-do="delete" title="Delete (Delete)" disabled=move || !remove::can_delete() on:click=move |_| actions::delete(false)><Picture icon=Icon::Delete/><span>"Delete"</span></button>
                <span class="sep"></span>
                <IconButton icon=Icon::RemoveLeft title="Remove left (Q)" disabled=empty on_click=|| actions::remove_side(true)/>
                <IconButton icon=Icon::RemoveRight title="Remove right (W)" disabled=empty on_click=|| actions::remove_side(false)/>
                <span class="sep"></span>
                <button class="b word" title="Add the chosen raw footage to the reel (E)" disabled=move || e.selection.read().raw.is_none() on:click=move |_| actions::add_to_reel()><Picture icon=Icon::Plus/><span>"Add to reel"</span></button>
                <span id="note">{move || e.notice.get().map(|(text, _)| text)}</span>
                <button class="b" data-do="snap" title="Snap (N)" aria-pressed=move || e.snap.get().to_string() on:click=move |_| e.snap.update(|s| *s = !*s)><Picture icon=Icon::Snap/><span>"Snap"</span></button>
                <span class="sep"></span>
                <IconButton icon=Icon::Minus title="Zoom out (Ctrl+-)" on_click=actions::zoom_out/>
                <input type="range" min="0" max="100" step="1" aria-label="Zoom" title="Zoom"
                    prop:value=move || actions::zoom_level().to_string()
                    on:input=move |ev| actions::zoom_to_level(event_target_value(&ev).parse().unwrap_or(0.0))/>
                <IconButton icon=Icon::Plus title="Zoom in (Ctrl++)" on_click=actions::zoom_in/>
                <button class="b" data-do="fit" title="Fit all (Shift+Z)" on:click=move |_| actions::zoom_fit()><Picture icon=Icon::Fit/><span>"Fit"</span></button>
            </div>
            <div id="overview" class="line">
                <div class="head"><span class="num">{move || viewport::shown_words(viewport::seconds_shown(&e.view.get(), &e.strip.read()))}</span></div>
                <div class="body"
                    on:pointerdown=mouse::overview_down
                    on:pointermove=mouse::overview_move
                    on:pointerup=move |ev| mouse::up(ev, parts)
                    on:dblclick=move |_| mouse::overview_double_click()>
                    <canvas data-part="overview"></canvas>
                    <div id="box" style=box_style></div>
                </div>
            </div>
            <div id="ruler" class="line">
                <div class="head"><span class="num">{now_text}</span></div>
                <div class="body" node_ref=ruler_body
                    on:pointerdown=mouse::ruler_down
                    on:pointermove=move |ev| mouse::moved(ev, parts)
                    on:pointerup=move |ev| mouse::up(ev, parts)
                    on:wheel=mouse::wheel>
                    <canvas data-part="ruler"></canvas>
                </div>
            </div>
            <div id="lanes" data-from=move || e.view.get().from.to_string() data-ppf=move || e.view.get().pixels_per_frame.to_string()>
                <Show when=has_slices>
                    <div class="lane stretches" style="--h: 16px">
                        <div class="head"><span class="n">"Stretches"</span></div>
                        <div class="body"
                            on:pointerdown=move |ev| mouse::down(Row::Stretches, ev, parts)
                            on:pointermove=move |ev| mouse::moved(ev, parts)
                            on:pointerup=move |ev| mouse::up(ev, parts)
                            on:contextmenu=move |ev| context(Row::Stretches, ev, parts)>
                            <canvas data-part="stretches"></canvas>
                        </div>
                    </div>
                </Show>
                <For each=move || lanes.get() key=|l| *l let(lane)>
                    {lane_view(lane, parts, empty)}
                </For>
            </div>
            <div id="head" style=move || head().map_or("display:none".to_string(), |x| format!("left: calc(var(--names) + {x}px)"))></div>
            <MenuLayer menus=menus/>
        </section>
    }
}

fn lane_view(
    lane: LaneKind,
    parts: Parts,
    empty: impl Fn() -> bool + Send + Sync + 'static,
) -> impl IntoView {
    let e = editor();
    let (name, class, var) = lane_name(lane);
    let settings = move || e.timeline.read().lane(lane);
    let toggle = move |change: fn(&mut LaneSettings)| {
        let mut to = settings();
        change(&mut to);
        e.edit(
            "Lane",
            vec![Command::SetLane {
                timeline: e.open_timeline.get_untracked(),
                lane,
                to,
            }],
        );
    };
    view! {
        <div class="lane" class:dim=move || settings().hidden || settings().muted data-lane=class style=move || format!("--h: max(var(--lane-{var}), {}px)", u32::from(parts.scene.read().rows_of(lane)) * 14)>
            <div class="head">
                <span class="n" title="Choose everything on this lane" on:click=move |_| remove::choose_lane(lane)
                    on:contextmenu=move |ev| remove::lane_menu(lane, &ev, parts.menus)>{name}</span>
                <span class="t">
                    <button title="Mute" aria-pressed=move || settings().muted.to_string() on:click=move |_| toggle(|s| s.muted = !s.muted)><Picture icon=Icon::Mute/></button>
                    <button title="Hide" aria-pressed=move || settings().hidden.to_string() on:click=move |_| toggle(|s| s.hidden = !s.hidden)><Picture icon=Icon::Hide/></button>
                </span>
            </div>
            <div class="body"
                on:pointerdown=move |ev| mouse::down(Row::Lane(lane), ev, parts)
                on:pointermove=move |ev| { mouse::hover(Row::Lane(lane), &ev, parts); mouse::moved(ev, parts) }
                on:pointerup=move |ev| mouse::up(ev, parts)
                on:wheel=mouse::wheel
                on:contextmenu=move |ev| context(Row::Lane(lane), ev, parts)>
                <canvas data-lane=class></canvas>
                <Show when=move || lane == LaneKind::Main && empty()><div class="first">"Your video goes here"</div></Show>
                {lane_hint(lane).map(|text| view! {
                    <Show when=move || parts.scene.read().lanes.get(&lane).is_none_or(Vec::is_empty)><div class="hint">{text}</div></Show>
                })}
            </div>
        </div>
    }
}

/// What a lane with nothing on it says it is for, in plain words.
fn lane_hint(lane: LaneKind) -> Option<&'static str> {
    match lane {
        LaneKind::Text => Some("Titles and words you add"),
        LaneKind::Overlay => Some("Pictures and videos on top"),
        LaneKind::Effects => Some("Zooms and shakes"),
        LaneKind::Music => Some("Music"),
        LaneKind::SoundEffects => Some("Sounds"),
        LaneKind::Main | LaneKind::Captions => None,
    }
}

/// Right-click. The event is a pointer event in the browsers we run in; if not, only the browser's own
/// menu is kept away.
fn context(row: Row, ev: web_sys::MouseEvent, parts: Parts) {
    match ev.clone().dyn_into::<web_sys::PointerEvent>() {
        Ok(pointer) => mouse::context_menu(row, pointer, parts),
        Err(_) => ev.prevent_default(),
    }
}

/// The place of the strip the playhead is at: in the reel, or in the raw footage while that is shown.
fn head_place(e: editor_ui_state::Editor) -> Option<f64> {
    if let Some(raw) = e.raw_at.get() {
        return e.strip.read().place_of(raw.media, raw.at);
    }
    Some(e.peek.get().unwrap_or_else(|| e.playhead.get()).0 as f64)
}

/// The lane under a point of the window, and how far from the left edge of its footage.
fn lane_under(x: f64, y: f64) -> Option<(LaneKind, f64)> {
    let document = web_sys::window()?.document()?;
    let lane = document
        .element_from_point(x as f32, y as f32)?
        .closest(".lane")
        .ok()??;
    let which = lane.get_attribute("data-lane")?;
    let kind = ALL_LANES.into_iter().find(|l| lane_name(*l).1 == which)?;
    let left = lane
        .query_selector(".body")
        .ok()??
        .get_bounding_client_rect()
        .left();
    Some((kind, x - left))
}

const ALL_LANES: [LaneKind; 7] = [
    LaneKind::Captions,
    LaneKind::Text,
    LaneKind::Overlay,
    LaneKind::Effects,
    LaneKind::Main,
    LaneKind::Music,
    LaneKind::SoundEffects,
];

fn canvases() -> Vec<(String, HtmlCanvasElement)> {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return Vec::new();
    };
    let Ok(all) = document.query_selector_all("#time canvas") else {
        return Vec::new();
    };
    (0..all.length())
        .filter_map(|i| {
            let canvas = all.item(i)?.dyn_into::<HtmlCanvasElement>().ok()?;
            let which = canvas
                .get_attribute("data-lane")
                .or_else(|| canvas.get_attribute("data-part"))?;
            Some((which, canvas))
        })
        .collect()
}

fn paint(f: &Frame) {
    let kinds: HashMap<&str, LaneKind> =
        ALL_LANES.into_iter().map(|l| (lane_name(l).1, l)).collect();
    for (which, canvas) in canvases() {
        match which.as_str() {
            "ruler" => draw::ruler(&canvas, &ruler::ticks(f.strip, &f.view), f, None),
            "stretches" => draw::stretches(&canvas, f),
            "overview" => draw::overview(&canvas, f),
            other => {
                if let Some(lane) = kinds.get(other) {
                    draw::lane(&canvas, *lane, f);
                }
            }
        }
    }
}
