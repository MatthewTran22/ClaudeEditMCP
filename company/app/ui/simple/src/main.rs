//! The simple window: everything a person needs while Claude does the editing. Add files, see the media,
//! see what Claude is doing and stop it, watch the finished videos, take Claude's changes back, undo.
//! The timeline and the full editor come later; this page uses only `Editor` and the kit.

use editor_core::{Frames, MediaKind, Ticks};
use editor_messages::{
    AssistantOrder, AssistantState, Connection, FinishedVideo, ImportTo, JobKind, JobState,
    MediaStatus, Reply, Request, WordsStatus, address,
};
use editor_ui_kit::{Icon, Picture};
use editor_ui_state::{Editor, add_files, ask, editor};
use leptos::ev;
use leptos::prelude::*;
use leptos::task::spawn_local;

fn main() {
    console_error_panic_hook::set_once();
    mount_to_body(App);
}

#[component]
fn App() -> impl IntoView {
    let e = editor_ui_state::start();
    // Files let go anywhere in this window go to the media list, because there is no timeline here.
    Effect::new(move |_| {
        if e.landing.get().is_none() {
            e.landing.set(Some(ImportTo::List));
        }
    });
    provide_context(Question(RwSignal::new(None)));
    window_event_listener(ev::keydown, move |k: web_sys::KeyboardEvent| keys(e, &k));
    view! {
        <div class="simple">
            <Waiting/>
            <Top/>
            <ClaudePart/>
            <MediaPart/>
            <ChangesPart/>
            <FinishedPart/>
        </div>
        <Asking/>
        <Notice/>
    }
}

/// Ctrl+V, Ctrl+Z and Ctrl+Shift+Z. In a browser Ctrl+V is the paste event, which `editor_ui_state` handles.
fn keys(e: Editor, k: &web_sys::KeyboardEvent) {
    if !(k.ctrl_key() || k.meta_key()) {
        return;
    }
    match k.key().to_lowercase().as_str() {
        "v" if e.has_window.get_untracked() => {
            k.prevent_default();
            e.send(Request::Paste {
                timeline: e.open_timeline.get_untracked(),
                at: Frames::ZERO,
                list_only: true,
            });
        }
        "z" if k.shift_key() => e.send(Request::Redo),
        "z" => e.send(Request::Undo),
        "y" => e.send(Request::Redo),
        _ => {}
    }
}

/// A question for the person: the sentence, and the request to send again with `even_mine` set.
#[derive(Clone, Copy)]
struct Question(RwSignal<Option<(String, Request)>>);

/// Takes things back. When that would also take back the person's own changes, ask before doing it.
fn take_back(e: Editor, request: Request) {
    let question = expect_context::<Question>().0;
    spawn_local(async move {
        match ask(request.clone()).await {
            Ok(_) => question.set(None),
            Err(problem) if problem.code == "has_your_changes" => {
                question.set(Some((problem.message, with_mine(request))))
            }
            Err(problem) => e.tell(&problem.message, false),
        }
    });
}

fn with_mine(request: Request) -> Request {
    match request {
        Request::UndoAllByClaude { .. } => Request::UndoAllByClaude { even_mine: true },
        Request::BeforeConnection { connection, .. } => Request::BeforeConnection {
            connection,
            even_mine: true,
        },
        other => other,
    }
}

#[component]
fn Asking() -> impl IntoView {
    let e = editor();
    let question = expect_context::<Question>().0;
    view! {
        {move || question.get().map(|(text, again)| view! {
            <div class="notice asking">
                <span>{text}</span>
                <button class="b box" on:click=move |_| { question.set(None); take_back(e, again.clone()) }>"Take mine back too"</button>
                <button class="b box" on:click=move |_| question.set(None)>"Cancel"</button>
            </div>
        })}
    }
}

/// A Claude that waits for the person to say yes. Nothing it asks for runs before that.
#[component]
fn Waiting() -> impl IntoView {
    let e = editor();
    let waiting = move || {
        e.assistant
            .get()
            .map(|a| {
                a.connections
                    .into_iter()
                    .filter(|c| !c.allowed)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    view! {
        <For each=waiting key=|c| c.id.clone() let(c)>
            {
                let (yes, no) = (c.id.clone(), c.id.clone());
                view! {
                    <div class="waiting">
                        <div class="grow">
                            <strong>"A new Claude wants to use your editor. Allow?"</strong>
                            <div class="dim">{c.name.clone()}</div>
                        </div>
                        <button class="b box" on:click=move |_| e.send(Request::Assistant(AssistantOrder::Allow { connection: yes.clone() }))>"Allow"</button>
                        <button class="b box" on:click=move |_| e.send(Request::Assistant(AssistantOrder::Remove { connection: no.clone() }))>"No"</button>
                    </div>
                }
            }
        </For>
    }
}

/// "Since 14:05" or, for another day, the date. The clock of this computer, as seen by the page.
fn since(seconds: u64) -> String {
    let when = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(seconds as f64 * 1000.0));
    let same_day = js_sys::Date::new_0().to_date_string() == when.to_date_string();
    let time = String::from(when.to_locale_time_string("default"))
        .chars()
        .take(5)
        .collect::<String>();
    if same_day {
        format!("since {time}")
    } else {
        format!(
            "since {}",
            String::from(when.to_locale_date_string("default", &wasm_bindgen::JsValue::UNDEFINED))
        )
    }
}

#[component]
fn Allowed(connection: Connection) -> impl IntoView {
    let e = editor();
    let (remove, back) = (connection.id.clone(), connection.id.clone());
    view! {
        <div class="row allowed">
            <span class="name">{connection.name.clone()}</span>
            <span class="dim num">{since(connection.since)}</span>
            <button class="b box" title="Put everything back to how it was before this Claude connected" on:click=move |_| take_back(e, Request::BeforeConnection { connection: back.clone(), even_mine: false })>
                <Picture icon=Icon::BringBack/>"Back to before"
            </button>
            <button class="b box" on:click=move |_| e.send(Request::Assistant(AssistantOrder::Remove { connection: remove.clone() }))>"Remove"</button>
        </div>
    }
}

#[component]
fn Top() -> impl IntoView {
    let e = editor();
    let nothing_to_undo = move || {
        e.history
            .with(|h| !h.steps.iter().any(|s| s.number <= h.now))
    };
    let nothing_to_redo = move || {
        e.history
            .with(|h| !h.steps.iter().any(|s| s.number > h.now))
    };
    view! {
        <header>
            <h1>{move || e.project.read().name.clone()}</h1>
            <span class="dim">{move || if e.connected.get() { "" } else { "Connecting" }}</span>
            <button class="b box" title="Undo (Ctrl+Z)" disabled=nothing_to_undo on:click=move |_| e.send(Request::Undo)><Picture icon=Icon::Undo/>"Undo"</button>
            <button class="b box" title="Redo (Ctrl+Shift+Z)" disabled=nothing_to_redo on:click=move |_| e.send(Request::Redo)><Picture icon=Icon::Redo/>"Redo"</button>
        </header>
    }
}

#[component]
fn ClaudePart() -> impl IntoView {
    let e = editor();
    view! {
        <section>
            <h2>"Claude"</h2>
            <div class="body">
                {move || match e.assistant.get() {
                    None => view! { <p class="quiet">"This copy has no Claude built in."</p> }.into_any(),
                    Some(status) => {
                        let (dot, line) = match &status.state {
                            AssistantState::NotConnected => ("dot", "Waiting for Claude to connect".to_string()),
                            AssistantState::Connected => ("dot ready", "Connected, waiting for work".to_string()),
                            AssistantState::Working { doing } => ("dot on", format!("Working: {doing}")),
                            AssistantState::Paused => ("dot", "Paused. Claude can look, but not change anything.".to_string()),
                            AssistantState::Failed => ("dot bad", "The last script did not work. Nothing was changed.".to_string()),
                        };
                        let allowed: Vec<Connection> = status.connections.iter().filter(|c| c.allowed).cloned().collect();
                        let paused = status.state == AssistantState::Paused;
                        let working = matches!(status.state, AssistantState::Working { .. });
                        view! {
                            <div class="claude">
                                <i class=dot></i>
                                <span class="grow" style="flex:1">{line}</span>
                                <button class="b box" disabled=!working on:click=move |_| e.send(Request::Assistant(AssistantOrder::Stop))><Picture icon=Icon::Close/>"Stop"</button>
                                <button class="b box" on:click=move |_| e.send(Request::Assistant(if paused { AssistantOrder::Continue } else { AssistantOrder::Pause }))>
                                    {if paused { "Continue" } else { "Pause" }}
                                </button>
                            </div>
                            {(!allowed.is_empty()).then(|| view! {
                                <div class="rows">
                                    {allowed.into_iter().map(|c| view! { <Allowed connection=c/> }).collect_view()}
                                </div>
                            })}
                            {status.result.map(|r| view! { <p class="quiet">{r}</p> })}
                            <p class="dim">"To connect Claude, add this address as a connector: " <code>{status.address}</code></p>
                        }
                            .into_any()
                    }
                }}
            </div>
        </section>
    }
}

#[component]
fn MediaPart() -> impl IntoView {
    let e = editor();
    let over = move || e.files_over.get().is_some();
    let drop_text = move || match e.files_over.get() {
        Some(spot) if spot.names.len() > 1 => format!("Let go to add {} files", spot.names.len()),
        Some(_) => "Let go to add the file".to_string(),
        None => "Drop files here, paste a picture (Ctrl+V), or".to_string(),
    };
    view! {
        <section>
            <h2>"Media" <span class="num">{move || e.project.read().media.len()}</span></h2>
            <div class="body">
                <div class="drop" class:over=over>
                    <span>{drop_text}</span>
                    <button class="b box" on:click=move |_| add_files(e, ImportTo::List)>"Choose files"</button>
                </div>
                <div class="rows">
                    <For each=move || e.project.get().media.clone() key=|m| (m.id, m.path.clone()) let(m)>
                        {
                            let id = m.id;
                            let (kind, length) = describe(&m.kind);
                            let status = move || e.media.with(|all| all.get(&id).cloned());
                            view! {
                                <div class="row">
                                    <span class="kind">{kind}</span>
                                    <span class="name" title=m.path.clone()>{m.name.clone()}</span>
                                    <span class="dim num">{length}</span>
                                    {let has_sound = m.kind.has_sound(); move || media_state(e, id, has_sound, status())}
                                </div>
                            }
                        }
                    </For>
                </div>
                {move || e.project.read().media.is_empty().then(|| view! { <p class="dim">"Nothing here yet."</p> })}
            </div>
        </section>
    }
}

fn describe(kind: &MediaKind) -> (&'static str, String) {
    let clock = |t: Ticks| {
        let s = t.seconds().max(0.0) as i64;
        if s >= 3600 {
            format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
        } else {
            format!("{}:{:02}", s / 60, s % 60)
        }
    };
    match kind {
        MediaKind::Video { length, .. } => ("Video", clock(*length)),
        MediaKind::Image { .. } => ("Image", String::new()),
        MediaKind::Loop { length, .. } => ("Gif", clock(*length)),
        MediaKind::Sound { length } => ("Sound", clock(*length)),
    }
}

fn media_state(
    e: Editor,
    id: editor_core::MediaId,
    has_sound: bool,
    status: Option<MediaStatus>,
) -> impl IntoView {
    let Some(status) = status else {
        return view! { <span></span> }.into_any();
    };
    if status.missing {
        return view! {
            <span class="bad">"Missing " <button class="b box" on:click=move |_| e.send(Request::FindFile { media: id, path: None })>"Find it"</button></span>
        }
        .into_any();
    }
    let words = match status.words {
        _ if !has_sound => String::new(),
        WordsStatus::Working { percent } => format!("words {percent}%"),
        WordsStatus::Done => "words ready".to_string(),
        WordsStatus::NoSpeech => "no speech".to_string(),
        WordsStatus::Failed { message } => message,
        WordsStatus::NotStarted => String::new(),
    };
    let ready = status.ready;
    view! {
        <span class="dim" style="display:flex;gap:8px;align-items:center">
            {words}
            {(ready < 100).then(|| view! { <span class="bar" title="Getting ready"><i style=format!("width:{ready}%")></i></span> })}
        </span>
    }
    .into_any()
}

#[component]
fn ChangesPart() -> impl IntoView {
    let e = editor();
    view! {
        <Show when=move || e.assistant.get().is_some() && !e.review.read().is_empty()>
            <section>
                <h2>
                    <span class="grow">"What Claude changed"</span>
                    <button class="b box" on:click=move |_| e.send(Request::KeepAll)><Picture icon=Icon::Check/>"Keep all"</button>
                    <button class="b box" on:click=move |_| take_back(e, Request::UndoAllByClaude { even_mine: false })><Picture icon=Icon::BringBack/>"Bring all back"</button>
                </h2>
                <div class="body">
                    <div class="rows">
                        <For each=move || e.review.get() key=|r| (r.id, r.undone) let(row)>
                            {
                                let id = row.id;
                                let undone = row.undone;
                                view! {
                                    <div class="row changes" class:undone=undone>
                                        <i class="mark"></i>
                                        <span class="name" title=row.words.clone()>
                                            {row.title.clone()}
                                            {(!row.words.is_empty()).then(|| view! { <span class="dim">"  \u{201c}" {row.words.clone()} "\u{201d}"</span> })}
                                        </span>
                                        <span class="bad">{row.warning.clone()}</span>
                                        <button class="b box" on:click=move |_| e.send(if undone { Request::RedoChange { row: id } } else { Request::UndoChange { row: id } })>
                                            <Picture icon=Icon::BringBack/>{if undone { "Do again" } else { "Bring back" }}
                                        </button>
                                    </div>
                                }
                            }
                        </For>
                    </div>
                </div>
            </section>
        </Show>
    }
}

#[component]
fn FinishedPart() -> impl IntoView {
    let e = editor();
    let finished = RwSignal::new(Vec::<FinishedVideo>::new());
    let chosen = RwSignal::new(None::<u32>);
    // Asked again whenever the jobs change: that is when an export finishes.
    Effect::new(move |_| {
        e.jobs.track();
        e.connected.track();
        spawn_local(async move {
            if let Ok(Reply::Finished(all)) = ask(Request::Finished).await {
                finished.set(all);
            }
        });
    });
    let running = move || {
        e.jobs
            .get()
            .into_iter()
            .filter(|j| {
                matches!(j.kind, JobKind::Export { .. })
                    && matches!(
                        j.state,
                        JobState::Waiting | JobState::Running | JobState::Paused
                    )
            })
            .collect::<Vec<_>>()
    };
    view! {
        <section>
            <h2>"Finished videos" <span class="num">{move || finished.read().len()}</span></h2>
            <div class="body">
                <For each=running key=|j| (j.id, j.percent) let(job)>
                    <div class="row" style="grid-template-columns:1fr auto auto">
                        <span class="name">{job.title.clone()}</span>
                        <span class="bar"><i style=format!("width:{}%", job.percent)></i></span>
                        <button class="b box" on:click=move |_| e.send(Request::CancelJob { job: job.id })>"Cancel"</button>
                    </div>
                </For>
                {move || chosen.get().map(|id| view! { <video controls=true autoplay=true src=address::finished(id)></video> })}
                <div class="rows">
                    <For each=move || finished.get() key=|v| (v.id, v.missing) let(video)>
                        {
                            let id = video.id;
                            let (path, path2) = (video.path.clone(), video.path.clone());
                            let length = video.length.map(|t| describe(&MediaKind::Sound { length: t }).1).unwrap_or_default();
                            view! {
                                <div class="row" class:chosen=move || chosen.get() == Some(id) style="grid-template-columns:1fr auto auto auto">
                                    <span class="name" title=video.path.clone()>{video.name.clone()}</span>
                                    <span class="dim num">{if video.missing { "File is gone".to_string() } else { length }}</span>
                                    <button class="b box" disabled=video.missing on:click=move |_| chosen.set(Some(id))><Picture icon=Icon::Play/>"Watch"</button>
                                    <button class="b box" disabled=video.missing on:click=move |_| e.send(Request::ShowInFolder { path: path.clone() }) title=path2.clone()>"Show in folder"</button>
                                </div>
                            }
                        }
                    </For>
                </div>
                {move || finished.read().is_empty().then(|| view! { <p class="dim">"Videos that Claude finishes appear here."</p> })}
            </div>
        </section>
    }
}

#[component]
fn Notice() -> impl IntoView {
    let e = editor();
    view! {
        {move || e.notice.get().map(|(text, can_undo)| view! {
            <div class="notice">
                <span>{text}</span>
                {can_undo.then(|| view! { <button class="b link" on:click=move |_| e.send(Request::Undo)>"Undo"</button> })}
            </div>
        })}
    }
}
