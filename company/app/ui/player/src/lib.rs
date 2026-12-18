//! The picture itself. `Stage` fills the box the preview gives it and shows `layers_at` the playhead,
//! or raw footage, or the source view. While playing it moves `Editor::playhead`; the sound is the clock.

mod keys;
mod player;
mod probe;
mod pure;
mod scene;
mod text;

use std::cell::RefCell;
use std::rc::Rc;

use editor_core::layers::{LayerKey, Paint, layers_at_in};
use editor_ui_state::editor;
use leptos::html;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use player::{Player, direct_of};
use scene::{Scene, Show};

/// How soon before a cut the next clip is made ready, in seconds.
const LOOK_AHEAD: f64 = 1.5;
/// How many seconds before a cut the engine is asked to have the next clips' videos ready.
const WARM_AHEAD: f64 = 20.0;
/// Words are drawn for a frame this high, whatever the size of the stage: sizes are parts of it.
const WORDS_FRAME_HEIGHT: u32 = 1080;

#[component]
pub fn Stage() -> impl IntoView {
    let e = editor();
    let layers = NodeRef::<html::Div>::new();
    let redraw = RwSignal::new(0u32);
    let moving = RwSignal::new(false);
    let missing = RwSignal::new(None::<String>);
    let player: Rc<RefCell<Option<Rc<RefCell<Player>>>>> = Rc::new(RefCell::new(None));
    // A timer is waiting to let go of videos that are kept but not used.
    let idle_timer = Rc::new(std::cell::Cell::new(false));
    keys::install(e);

    // The player is made once the element is on the page; then the page's clock starts.
    {
        let player = player.clone();
        Effect::new(move |_| {
            let Some(root) = layers.get() else { return };
            if player.borrow().is_some() {
                return;
            }
            let shared = Rc::new(RefCell::new(Player::new(
                Scene::new(root.unchecked_into(), redraw),
                moving,
            )));
            *player.borrow_mut() = Some(shared.clone());
            run_clock(shared, e);
            // Draw what is there now.
            redraw.update(|n| *n += 1);
        });
    }

    {
        let player = player.clone();
        Effect::new(move |_| {
            redraw.track();
            let moving = moving.get();
            let frame = e.peek.get().unwrap_or_else(|| e.playhead.get());
            let (project, t, layout, captions) = (
                e.project.get(),
                e.timeline.get(),
                e.layout.get(),
                e.captions.get(),
            );
            let (speed, playing) = (e.play_speed.get(), e.playing.get());
            let media = e.media.read();
            let library = e.library.read();
            let source = e.source.get();
            let raw = e.raw_at.get();
            let volume = e.listening_volume.get();
            let Some(shared) = player.borrow().clone() else {
                return;
            };
            // The clock is stepping at this moment; the next step draws again.
            let Ok(mut p) = shared.try_borrow_mut() else {
                redraw.update(|n| *n += 1);
                return;
            };
            p.set_volume(volume);
            let shape = t.shape.ratio();
            let words = (
                (WORDS_FRAME_HEIGHT as f32 * shape).round() as u32,
                WORDS_FRAME_HEIGHT,
            );
            let coming_in = layout
                .clip_at(frame)
                .map_or(f64::MAX, |c| (c.to - frame).seconds(t.rate));
            let (layers_now, coming) = if raw.is_none() && source.is_none() {
                let now = layers_at_in(&project, Some(&**library), &t, &layout, &captions, frame);
                (
                    now,
                    coming_clips(&project, &library, &t, &layout, &captions, frame, moving),
                )
            } else {
                (Vec::new(), Vec::new())
            };
            let show = Show {
                layers: &layers_now,
                coming: &coming,
                coming_in,
                running: moving,
                speed,
                project: &project,
                media: &media,
                frame: words,
                redraw,
            };
            let began = web_sys::window()
                .and_then(|w| w.performance())
                .map_or(0.0, |p| p.now());
            if moving && raw.is_none() && source.is_none() {
                let ahead = upcoming_clips(&project, &**library, &t, &layout, &captions, frame);
                scene::warm(&ahead, &show);
            }
            let seen = match direct_of(e, source) {
                Some(d) => {
                    p.scene
                        .show_direct(d.media, d.at, playing, volume as f64 / 100.0, &show)
                }
                None => p.scene.show(&show),
            };
            if !playing {
                p.scene.pause_all();
                // Standing still: after a moment the videos kept for the next jump are let go.
                if !idle_timer.get() {
                    idle_timer.set(true);
                    let (shared, flag) = (shared.clone(), idle_timer.clone());
                    let later = Closure::once_into_js(move || {
                        flag.set(false);
                        if let Ok(mut p) = shared.try_borrow_mut() {
                            p.scene.release_idle();
                        }
                    });
                    if let Some(window) = web_sys::window() {
                        window
                            .set_timeout_with_callback_and_timeout_and_arguments_0(
                                later.unchecked_ref(),
                                pure::IDLE_RELEASE_MS,
                            )
                            .ok();
                    }
                }
            }
            drop((p, media, library));
            record_cost(began);
            // Never a black stage without a reason.
            let empty_reel = raw.is_none() && source.is_none() && layout.length == editor_core::Frames::ZERO;
            let empty_note = empty_reel.then(|| {
                if t.raw.is_empty() {
                    "Nothing here yet. Add a video from the Media list.".to_string()
                } else {
                    "The reel is empty. Press Play to watch the recording, or click it in the timeline.".to_string()
                }
            });
            missing.set(seen.missing.or(seen.note).or(empty_note));
            for media in seen.to_try {
                probe::check(media);
            }
        });
    }

    let ratio = move || e.timeline.read().shape.ratio();
    view! {
        <div class="stagefit">
            <div class="frame" style=move || format!("--ratio:{}", ratio())>
                <div class="layers" node_ref=layers></div>
                <Show when=move || e.raw_at.get().is_some()>
                    <div class="tag">"Raw footage"</div>
                </Show>
                {move || missing.get().map(|text| view! { <div class="missing">{text}</div> })}
            </div>
        </div>
    }
}

/// The first picture of the clip that comes next, if a cut is near: its video is made ready early.
fn coming_clips(
    project: &editor_core::Project,
    library: &editor_core::Library,
    t: &editor_core::Timeline,
    layout: &editor_core::layout::Layout,
    captions: &[editor_core::captions::Caption],
    frame: editor_core::Frames,
    moving: bool,
) -> Vec<editor_core::layers::Layer> {
    let Some(placed) = moving.then(|| layout.clip_at(frame)).flatten() else {
        return Vec::new();
    };
    let near = editor_core::Frames::from_seconds(LOOK_AHEAD, t.rate);
    if placed.to - frame > near || placed.to >= layout.main_length {
        return Vec::new();
    }
    layers_at_in(project, Some(library), t, layout, captions, placed.to)
        .into_iter()
        .filter(|l| {
            matches!(l.key, LayerKey::Clip(_) | LayerKey::Behind(_))
                && matches!(l.paint, Paint::Video { .. })
        })
        .collect()
}

/// The first pictures of the next two clips, when they start within `WARM_AHEAD` seconds: their videos are
/// asked for early (a long file opens in a window that is made when first asked for).
fn upcoming_clips(
    project: &editor_core::Project,
    library: &editor_core::Library,
    t: &editor_core::Timeline,
    layout: &editor_core::layout::Layout,
    captions: &[editor_core::captions::Caption],
    frame: editor_core::Frames,
) -> Vec<editor_core::layers::Layer> {
    let horizon = editor_core::Frames::from_seconds(WARM_AHEAD, t.rate);
    let mut out = Vec::new();
    let mut at = frame;
    for _ in 0..2 {
        let Some(placed) = layout.clip_at(at) else { break };
        if placed.to - frame > horizon || placed.to >= layout.main_length {
            break;
        }
        out.extend(
            layers_at_in(project, Some(library), t, layout, captions, placed.to)
                .into_iter()
                .filter(|l| matches!(l.paint, Paint::Video { .. })),
        );
        at = placed.to;
    }
    out
}

/// The step of the clock, kept so that it can ask for itself again.
type Step = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

/// Calls `Player::tick` before every picture the window draws.
fn run_clock(player: Rc<RefCell<Player>>, e: editor_ui_state::Editor) {
    let again: Step = Rc::new(RefCell::new(None));
    let next = again.clone();
    *again.borrow_mut() = Some(Closure::new(move || {
        if let Ok(mut p) = player.try_borrow_mut() {
            let shared = player.clone();
            p.tick(e, &shared);
        }
        if let (Some(window), Some(step)) = (web_sys::window(), next.borrow().as_ref()) {
            window
                .request_animation_frame(step.as_ref().unchecked_ref())
                .ok();
        }
    }));
    if let (Some(window), Some(step)) = (web_sys::window(), again.borrow().as_ref()) {
        window
            .request_animation_frame(step.as_ref().unchecked_ref())
            .ok();
    }
}

/// Space, and the Play button.
pub fn play_or_pause() {
    keys::play_or_pause(editor());
}

thread_local! {
    /// Milliseconds the stage took to show each moment: sum, most, and how many.
    static COST: std::cell::Cell<(f64, f64, u32)> = const { std::cell::Cell::new((0.0, 0.0, 0)) };
}

/// Keeps what showing a moment costs, and every 30 moments writes the mean and the worst to
/// `data-stage-ms` on the page, for whoever measures it ("0.42/1.9/30").
fn record_cost(began: f64) {
    let Some(performance) = web_sys::window().and_then(|w| w.performance()) else {
        return;
    };
    let took = performance.now() - began;
    let (sum, worst, n) = COST.get();
    let (sum, worst, n) = (sum + took, worst.max(took), n + 1);
    if n >= 30 {
        if let Some(root) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
        {
            root.set_attribute(
                "data-stage-ms",
                &format!("{:.3}/{:.3}/{n}", sum / f64::from(n), worst),
            )
            .ok();
        }
        COST.set((0.0, 0.0, 0));
    } else {
        COST.set((sum, worst, n));
    }
}
