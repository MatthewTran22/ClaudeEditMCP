//! "Your video": the moments of the video in order, what the person can do with each, and the small
//! player where one is watched. Nothing here ever starts playing by itself: only a press on Play does.

use editor_core::{Command, Frames, MediaId, Slice, SliceChange, SliceId, SliceState, Span, Ticks};
use editor_messages::{
    ExportOrder, ExportSize, Preview, PreviewState, Reply, Request, Watching, address,
};
use editor_ui_kit::{Icon, Picture};
use editor_ui_state::{Editor, ask, editor};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

use crate::slice_words::{self as words, Shown};

/// What the player and the rows share.
#[derive(Clone, Copy)]
struct Front {
    /// What is in the player: a slice, or None for the whole video. Outer None: nothing is open.
    target: RwSignal<Option<Option<SliceId>>>,
    /// The engine's answer for what is in the player now. Cleared the moment the target or what it shows
    /// changes, so the old picture is never shown as the new one.
    reply: RwSignal<Option<Preview>>,
    /// Why there is no preview, when there is none.
    failed: RwSignal<Option<String>>,
    /// Play was pressed while the preview was still being made.
    play_when_ready: RwSignal<bool>,
    /// Which question each answer belongs to: an older answer is thrown away.
    round: RwSignal<u32>,
    /// The line that says how to ask for a change is open, under the player.
    not_yet: RwSignal<bool>,
    dragging: RwSignal<Option<SliceId>>,
    /// The gap the dragged row would go into: 0 is before the first row.
    gap: RwSignal<Option<usize>>,
    show_dropped: RwSignal<bool>,
}

/// Puts a slice, or the whole video, in the player. Never starts it unless `play`, which only a press on
/// Play asks for.
fn open(e: Editor, front: Front, target: Option<SliceId>, play: bool) {
    front.target.set(Some(target));
    front.play_when_ready.set(play);
    front.reply.set(None);
    front.failed.set(None);
    front.not_yet.set(false);
    let round = front.round.get_untracked() + 1;
    front.round.set(round);
    let timeline = e.open_timeline.get_untracked();
    if target.is_some_and(|id| uncut(e, id).is_some()) {
        // The recording itself is shown. There is nothing to make.
        let watching = Watching {
            timeline,
            slice: target,
            at: Frames(0),
            playing: false,
        };
        spawn_local(async move {
            drop(ask(Request::Watching(watching)).await);
        });
        return;
    }
    spawn_local(async move {
        let answer = ask(Request::Preview {
            timeline,
            slice: target,
        })
        .await;
        if front.round.get_untracked() != round {
            return;
        }
        match answer {
            Ok(Reply::Preview(preview)) => {
                // Stopped at the start, so that Claude knows what is in front of the person.
                tell_engine(e, &preview, 0.0, false);
                front.reply.set(Some(preview));
            }
            Ok(_) => {}
            Err(problem) => front.failed.set(Some(problem.message)),
        }
    });
}

/// Where in the recording a moment is that nobody edited yet. None once it has clips of its own.
fn uncut(e: Editor, id: SliceId) -> Option<(MediaId, Span)> {
    e.timeline
        .with(|t| t.slice(id).cloned())
        .filter(|s| matches!(s.state, SliceState::Idea | SliceState::Kept))
        .and_then(|s| s.source)
}

/// What is being watched and where it is stopped, for Claude's "this one". Sent when it changes, never
/// while it plays.
fn tell_engine(e: Editor, preview: &Preview, seconds: f64, playing: bool) {
    let rate = e.timeline.get_untracked().rate;
    let at = words::timeline_frame(preview.stretch, seconds, rate);
    let watching = Watching {
        timeline: preview.timeline,
        slice: preview.slice,
        at,
        playing,
    };
    // A refusal here is of no use to the person.
    spawn_local(async move {
        drop(ask(Request::Watching(watching)).await);
    });
}

/// One command that changes a slice's state, as one step that the person can undo.
fn set_state(e: Editor, slice: &Slice, to: SliceState, title: &str) {
    e.edit(
        &format!("{title} \u{201c}{}\u{201d}", slice.name),
        vec![Command::ChangeSlice {
            slice: slice.id,
            to: SliceChange {
                state: Some(to),
                ..SliceChange::default()
            },
        }],
    );
}

fn move_slice(e: Editor, slice: SliceId, after: Option<SliceId>) {
    e.edit("Move a moment", vec![Command::MoveSlice { slice, after }]);
}

/// The row gets the keyboard focus back after it moved: moving a node in the page drops the focus.
fn focus_again(slice: SliceId) {
    spawn_local(async move {
        gloo_timers::future::TimeoutFuture::new(150).await;
        let found = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id(&format!("slice-{}", slice.0)))
            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok());
        if let Some(row) = found {
            drop(row.focus());
        }
    });
}

/// Called once by the page: what the rows and the player share, and what keeps the player honest.
pub fn start() {
    let e = editor();
    let front = Front {
        target: RwSignal::new(None),
        reply: RwSignal::new(None),
        failed: RwSignal::new(None),
        play_when_ready: RwSignal::new(false),
        round: RwSignal::new(0),
        not_yet: RwSignal::new(false),
        dragging: RwSignal::new(None),
        gap: RwSignal::new(None),
        show_dropped: RwSignal::new(false),
    };
    provide_context(front);

    // Claude put something in front of the person. It is shown, and stays stopped.
    Effect::new(move |_| {
        if let Some((slice, _)) = e.put_in_front.get() {
            open(e, front, slice, false);
        }
    });
    // What is in the player changed: ask again, and show nothing until the new answer is here.
    let shows = Memo::new(move |_| {
        front
            .target
            .get()
            .map(|target| (target, words::what_shows(&e.timeline.read(), target)))
    });
    Effect::new(move |before: Option<Option<(Option<SliceId>, Shown)>>| {
        let now = shows.get();
        if let (Some(Some((was, shown))), Some((target, now_shown))) = (&before, &now)
            && was == target
            && shown != now_shown
        {
            open(e, front, *target, false);
        }
        now
    });
}

#[component]
pub fn YourVideo() -> impl IntoView {
    let e = editor();
    let front = expect_context::<Front>();
    let slices = Memo::new(move |_| e.timeline.with(|t| t.slices.clone()));
    let shown_rows = Memo::new(move |_| {
        slices
            .get()
            .into_iter()
            .filter(|s| s.state != SliceState::Dropped)
            .collect::<Vec<_>>()
    });
    let dropped = Memo::new(move |_| {
        slices
            .get()
            .into_iter()
            .filter(|s| s.state == SliceState::Dropped)
            .collect::<Vec<_>>()
    });
    let order = Memo::new(move |_| shown_rows.get().iter().map(|s| s.id).collect::<Vec<_>>());
    let next = Memo::new(move |_| words::next_to_edit(&slices.get()));
    let rows = move || {
        shown_rows
            .get()
            .into_iter()
            .enumerate()
            .map(|(i, s)| (s, i))
            .collect::<Vec<_>>()
    };
    let has_video = move || e.layout.read().length.0 > 0;
    view! {
        <section class="yours">
            <h2>
                <span class="grow">"Your video"</span>
                <span class="dim">{move || words::progress(&slices.read()).unwrap_or_default()}</span>
            </h2>
            <div class="body">
                {move || slices.read().is_empty().then(|| view! {
                    <p class="dim">"No moments yet. Ask Claude to look through your recording and pick the best moments."</p>
                })}
                <div class="slices" on:dragleave=move |_| front.gap.set(None)>
                    <For each=rows key=|(s, i)| (s.id, s.name.clone(), s.why.clone(), words::state_words(s.state, false), *i) let((slice, index))>
                        <SliceRow slice=slice index=index order=order next=next/>
                    </For>
                </div>
                {move || (!dropped.read().is_empty()).then(|| view! {
                    <button class="b link folded" on:click=move |_| front.show_dropped.update(|s| *s = !*s)>
                        <Picture icon=Signal::derive(move || if front.show_dropped.get() { Icon::Up } else { Icon::Down })/>
                        {move || format!("{} dropped", dropped.read().len())}
                    </button>
                })}
                <Show when=move || front.show_dropped.get()>
                    <div class="slices">
                        <For each=move || dropped.get() key=|s| (s.id, s.name.clone()) let(slice)>
                            <DroppedRow slice=slice/>
                        </For>
                    </div>
                </Show>
                <Show when=has_video>
                    <div class="actions">
                        <button class="b box" title="Watch the whole video, from the first moment to the last" on:click=move |_| open(e, front, None, true)><Picture icon=Icon::Play/>"Play it all"</button>
                        <span class="grow"></span>
                        <button class="b main" title="Make the finished video file" on:click=move |_| export(e)>"Export"</button>
                    </div>
                </Show>
            </div>
        </section>
    }
}

/// Makes the finished video of the open edit, at the normal size. It shows up under "Finished videos".
fn export(e: Editor) {
    let timeline = e.timeline.get_untracked();
    let name = if timeline.name.trim().is_empty() {
        "Video".to_string()
    } else {
        timeline.name.clone()
    };
    e.send(Request::Export {
        order: ExportOrder {
            timelines: vec![timeline.id],
            name,
            folder: format!("{}/exports", e.folder.get_untracked()),
            size: ExportSize::P1080,
            without_missing: false,
            stretch: None,
            upscale: false,
        },
    });
}

/// The small player, beside the list so that it stays in view. Shows the preview made for exactly what is
/// on the timeline now, or how far along it is.
#[component]
pub fn Watching() -> impl IntoView {
    let e = editor();
    let front = expect_context::<Front>();
    // The newest word about the preview we asked for: the answer, or a later event with the same key.
    let shown = Memo::new(move |_| {
        front
            .reply
            .get()
            .map(|r| e.previews.with(|all| all.get(&r.key).cloned()).unwrap_or(r))
    });
    let slice = move || match front.target.get() {
        Some(Some(id)) => e.timeline.read().slice(id).cloned(),
        _ => None,
    };
    let title = move || slice().map_or("The whole video".to_string(), |s| s.name);
    // A memo, so that pressing Keep does not stop what is playing.
    let raw = Memo::new(move |_| front.target.get().flatten().and_then(|id| uncut(e, id)));
    let section = NodeRef::<leptos::html::Section>::new();
    // Pressing Play on a row far down the page must bring the player into view.
    Effect::new(move |_| {
        if front.target.get().is_some()
            && let Some(section) = section.get()
        {
            section.scroll_into_view();
        }
    });
    view! {
        <section class="watching" node_ref=section hidden=move || front.target.get().is_none()>
            <h2>
                <span class="grow name">{title}</span>
                <button class="b box" on:click=move |_| { front.target.set(None); front.reply.set(None); front.not_yet.set(false) }><Picture icon=Icon::Close/>"Close"</button>
            </h2>
            <div class="body">
                {move || match raw.get() {
                    Some((media, span)) => recording_box(front, media, span).into_any(),
                    None => match (front.failed.get(), shown.get()) {
                    (Some(message), _) => view! {
                        <p class="problem"><Picture icon=Icon::Warning/><span>{crate::say::tidy_message(&message)}</span></p>
                    }.into_any(),
                    (None, None) => making(None).into_any(),
                    (None, Some(p)) => match p.state.clone() {
                        PreviewState::Making { percent } => making(Some(percent)).into_any(),
                        PreviewState::Failed { message } => view! {
                            <p class="problem"><Picture icon=Icon::Warning/><span>{crate::say::tidy_message(&message)}</span></p>
                        }.into_any(),
                        PreviewState::Ready => watch_box(e, front, p).into_any(),
                    },
                    },
                }}
                {move || slice().filter(|s| s.state == SliceState::Idea).map(|s| {
                    let dropped = s.clone();
                    view! {
                        <div class="actions">
                            <button class="b box" on:click=move |_| set_state(e, &s, SliceState::Kept, "Keep")><Picture icon=Icon::Check/>"Keep"</button>
                            <button class="b box" on:click=move |_| { set_state(e, &dropped, SliceState::Dropped, "Drop"); front.target.set(None) }>"Drop"</button>
                        </div>
                    }
                })}
                {move || slice().filter(|s| s.state == SliceState::Draft).map(|s| {
                    view! {
                        <div class="actions">
                            <button class="b box" title="Happy with it. Claude will leave it alone." on:click=move |_| set_state(e, &s, SliceState::Good, "Mark good")><Picture icon=Icon::Check/>"Good"</button>
                            <button class="b box" title="Say what to change" on:click=move |_| front.not_yet.set(true)>"Not yet"</button>
                        </div>
                    }
                })}
                {move || front.not_yet.get().then(|| view! {
                    <p class="say">
                        <span>{words::not_yet_line(&title())}</span>
                        <button class="b icon" title="Close" aria-label="Close" on:click=move |_| front.not_yet.set(false)><Picture icon=Icon::Close/></button>
                    </p>
                })}
            </div>
        </section>
    }
}

/// A moment nobody edited yet, played from the recording itself. The browser stops at the end of it.
fn recording_box(front: Front, media: MediaId, span: Span) -> impl IntoView {
    let (from, to) = (span.from.seconds(), span.to.seconds());
    let src = format!("{}#t={from:.2},{to:.2}", address::original(media));
    let video = NodeRef::<leptos::html::Video>::new();
    let broken = RwSignal::new(false);
    view! {
        <video
            node_ref=video
            controls=true
            preload="auto"
            src=src
            on:error=move |_| broken.set(true)
            on:canplay=move |_| {
                // Play was pressed on the row.
                if front.play_when_ready.get_untracked() {
                    front.play_when_ready.set(false);
                    if let Some(video) = video.get_untracked() {
                        drop(video.play());
                    }
                }
            }
        ></video>
        {move || broken.get().then(|| view! {
            <p class="problem"><Picture icon=Icon::Warning/><span>"This recording cannot be played here."</span></p>
        })}
        <div class="actions">
            <span class="dim grow">"Straight from your recording, not edited yet."</span>
            <button
                class="b box"
                on:click=move |_| {
                    if let Some(video) = video.get_untracked() {
                        // Asking for the part again makes the browser stop at its end again.
                        video.set_src(&format!("{}#t={from:.2},{to:.2}", address::original(media)));
                        front.play_when_ready.set(true);
                    }
                }
            ><Picture icon=Icon::Play/>"From the start"</button>
        </div>
    }
}

fn making(percent: Option<u8>) -> impl IntoView {
    view! {
        <div class="making">
            <span>"Making it, then you can watch it."</span>
            <span class="bar"><i style=format!("width:{}%", percent.unwrap_or(0))></i></span>
        </div>
    }
}

/// Tells the engine where the video stopped or started. `playing` None: whatever the video is doing now.
fn reported(e: Editor, preview: Preview, ev: web_sys::Event, playing: Option<bool>) {
    if let Some(video) = ev
        .target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlMediaElement>().ok())
    {
        let playing = playing.unwrap_or(!video.paused());
        tell_engine(e, &preview, video.current_time(), playing);
    }
}

/// The video itself, with the browser's own controls. No `autoplay`: it starts only when the person
/// pressed Play, and then only once.
fn watch_box(e: Editor, front: Front, preview: Preview) -> impl IntoView {
    let src = address::preview(&preview.key);
    let (for_play, for_pause, for_seek, for_end) = (
        preview.clone(),
        preview.clone(),
        preview.clone(),
        preview.clone(),
    );
    view! {
        <video
            controls=true
            preload="auto"
            src=src
            on:canplay=move |ev: web_sys::Event| {
                // Play was pressed on a row while this was still being made.
                if front.play_when_ready.get_untracked() {
                    front.play_when_ready.set(false);
                    if let Some(video) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlMediaElement>().ok()) {
                        drop(video.play());
                    }
                }
            }
            on:play=move |ev: web_sys::Event| reported(e, for_play.clone(), ev, Some(true))
            on:pause=move |ev: web_sys::Event| reported(e, for_pause.clone(), ev, Some(false))
            on:seeked=move |ev: web_sys::Event| reported(e, for_seek.clone(), ev, None)
            on:ended=move |ev: web_sys::Event| reported(e, for_end.clone(), ev, Some(false))
        ></video>
    }
}

/// How far down the row the pointer is decides if the dragged row goes before or after it.
fn gap_for(ev: &web_sys::DragEvent, index: usize) -> usize {
    let half = ev
        .current_target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        .map(|el| {
            let rect = el.get_bounding_client_rect();
            f64::from(ev.client_y()) > rect.top() + rect.height() / 2.0
        })
        .unwrap_or(false);
    if half { index + 1 } else { index }
}

#[component]
fn SliceRow(
    slice: Slice,
    index: usize,
    order: Memo<Vec<SliceId>>,
    next: Memo<Option<SliceId>>,
) -> impl IntoView {
    let e = editor();
    let front = expect_context::<Front>();
    let id = slice.id;
    let state = slice.state;
    let length = {
        let slice = slice.clone();
        move || {
            let t = e.timeline.get();
            let playing = e.layout.read().slice(&t, slice.id);
            words::length_line(&slice, playing, t.rate)
        }
    };
    let state_class = match state {
        SliceState::Good => "state good",
        SliceState::Draft => "state ready",
        _ => "state",
    };
    // How far the preview of this one is, while it is the one in the player and still being made.
    let being_made = move || {
        // A moment that is not edited yet plays from the recording: nothing is made for it.
        if front.target.get() != Some(Some(id)) || uncut(e, id).is_some() {
            return None;
        }
        let reply = front.reply.get();
        let latest = reply.map(|r| e.previews.with(|all| all.get(&r.key).cloned()).unwrap_or(r));
        match latest {
            None if front.failed.get().is_none() => Some(0),
            Some(p) => match p.state {
                PreviewState::Making { percent } => Some(percent),
                _ => None,
            },
            None => None,
        }
    };
    let state_line =
        move || words::row_state_words(state, next.get() == Some(id), being_made().is_some());
    let chosen = move || front.target.get() == Some(Some(id));
    let name = slice.name.clone();
    let (a, b) = (slice.clone(), slice.clone());
    let why_full = slice.why.clone();
    // A picture from a little way in: the very first one is often still the scene before.
    let picture = slice.source.map(|(media, span)| {
        let at = Ticks(span.from.0 + (span.to.0 - span.from.0) / 3);
        address::still(media, at, 160)
    });
    let watch_recording = {
        let has_source = slice.source.is_some();
        move || {
            has_source.then(|| view! {
            <button class="b box" title="Watch this part of your recording" on:click=move |_| open(e, front, Some(id), true)><Picture icon=Icon::Play/>"Play"</button>
        })
        }
    };
    let buttons = match state {
        SliceState::Idea => view! {
            {watch_recording()}
            <button class="b box" on:click=move |_| set_state(e, &a, SliceState::Kept, "Keep")><Picture icon=Icon::Check/>"Keep"</button>
            <button class="b box" on:click=move |_| set_state(e, &b, SliceState::Dropped, "Drop")>"Drop"</button>
        }
        .into_any(),
        SliceState::Kept => view! {
            {watch_recording()}
            <button class="b box" title="Leave it out of the video. You can bring it back." on:click=move |_| set_state(e, &a, SliceState::Dropped, "Drop")>"Drop"</button>
        }
        .into_any(),
        SliceState::Draft => view! {
            <button class="b box" disabled=move || being_made().is_some() title="Plays once it is made" on:click=move |_| open(e, front, Some(id), true)><Picture icon=Icon::Play/>"Play"</button>
            <button class="b box" title="Happy with it. Claude will leave it alone." on:click=move |_| set_state(e, &a, SliceState::Good, "Mark good")><Picture icon=Icon::Check/>"Good"</button>
            <button class="b box" title="Say what to change" on:click=move |_| { open(e, front, Some(id), false); front.not_yet.set(true) }>"Not yet"</button>
        }
        .into_any(),
        SliceState::Good => view! {
            <button class="b box" disabled=move || being_made().is_some() title="Plays once it is made" on:click=move |_| open(e, front, Some(id), true)><Picture icon=Icon::Play/>"Play"</button>
            <button class="b box" title="Let Claude change it again" on:click=move |_| set_state(e, &a, SliceState::Draft, "Open again")>"Open again"</button>
        }
        .into_any(),
        SliceState::Dropped => view! { <span></span> }.into_any(),
    };
    view! {
        <div
            class="slice"
            class:chosen=chosen
            class:before=move || front.gap.get() == Some(index) && front.dragging.get().is_some()
            class:after=move || front.gap.get() == Some(index + 1) && index + 1 == order.read().len() && front.dragging.get().is_some()
            id=format!("slice-{}", id.0)
            tabindex="0"
            draggable="true"
            title="Drag to change the order, or press Alt and the arrow keys"
            on:dragstart=move |ev: web_sys::DragEvent| {
                front.dragging.set(Some(id));
                if let Some(transfer) = ev.data_transfer() {
                    transfer.set_effect_allowed("move");
                    // Some browsers do not start a drag with nothing in it.
                    drop(transfer.set_data("text/plain", &format!("s{}", id.0)));
                }
            }
            on:dragover=move |ev: web_sys::DragEvent| {
                if front.dragging.get_untracked().is_some() {
                    ev.prevent_default();
                    front.gap.set(Some(gap_for(&ev, index)));
                }
            }
            on:drop=move |ev: web_sys::DragEvent| {
                ev.prevent_default();
                if let (Some(moved), Some(gap)) = (front.dragging.get_untracked(), front.gap.get_untracked())
                    && let Some(after) = words::put_before(&order.read_untracked(), moved, gap)
                {
                    move_slice(e, moved, after);
                }
                front.dragging.set(None);
                front.gap.set(None);
            }
            on:dragend=move |_| { front.dragging.set(None); front.gap.set(None) }
            on:keydown=move |k: web_sys::KeyboardEvent| {
                let by = match (k.alt_key(), k.key().as_str()) {
                    (true, "ArrowUp") => -1,
                    (true, "ArrowDown") => 1,
                    _ => return,
                };
                k.prevent_default();
                if let Some(after) = words::step(&order.read_untracked(), id, by) {
                    move_slice(e, id, after);
                    focus_again(id);
                }
            }
        >
            <span class="grip"><Picture icon=Icon::Grip/></span>
            <span class="number num">{index + 1}</span>
            {picture.map(|src| view! { <img class="still" src=src loading="lazy" alt="" draggable="false"/> })}
            <span class="info">
                <span class="name" title=name.clone()>{name.clone()}</span>
                {(!why_full.is_empty()).then(|| view! { <span class="why" title=why_full.clone()>{why_full.clone()}</span> })}
                <span class="sub">
                    <span class="num">{length}</span>
                    <span class=state_class>{state_line}</span>
                    {move || being_made().map(|p| view! { <span class="making-line">{format!("Making it {p}%")}</span> })}
                </span>
            </span>
            <span class="buttons">{buttons}</span>
        </div>
    }
}

/// A dropped one, folded away until the person looks. It can come back.
#[component]
fn DroppedRow(slice: Slice) -> impl IntoView {
    let e = editor();
    let again = slice.clone();
    view! {
        <div class="slice dropped">
            <span class="info">
                <span class="name" title=slice.name.clone()>{slice.name.clone()}</span>
                <span class="sub"><span class="state">"Dropped"</span></span>
            </span>
            <span class="buttons">
                <button class="b box" title="Put it back in the video" on:click=move |_| set_state(e, &again, SliceState::Kept, "Bring back")>"Bring back"</button>
            </span>
        </div>
    }
}
