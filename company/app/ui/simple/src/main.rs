//! The simple window: everything a person needs while Claude does the editing. Add files, see the media,
//! see what Claude is doing and stop it, watch the finished videos, take Claude's changes back, undo.
//! The timeline and the full editor come later; this page uses only `Editor` and the kit.

mod say;
mod slice_words;
mod slices;

use editor_core::{Command, Frames, MediaId, MediaKind};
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
    slices::start();
    window_event_listener(ev::keydown, move |k: web_sys::KeyboardEvent| keys(e, &k));
    view! {
        <div class="simple">
            <Waiting/>
            <Top/>
            <Notice/>
            <div class="column">
                <ClaudePart/>
                <slices::YourVideo/>
                <MediaPart/>
                <ChangesPart/>
            </div>
            <div class="column">
                <slices::Watching/>
                <FinishedPart/>
            </div>
            <Asking/>
        </div>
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
struct Question(RwSignal<Option<Asked>>);

/// The sentence, the words of the yes button, and the request to send again once the person says yes.
type Asked = (String, &'static str, Request);

/// Takes things back. When that would also take back the person's own changes, ask before doing it.
fn take_back(e: Editor, request: Request) {
    let question = expect_context::<Question>().0;
    spawn_local(async move {
        match ask(request.clone()).await {
            Ok(_) => question.set(None),
            Err(problem) => match say::confirm_label(&problem.code) {
                Some(label) => {
                    question.set(Some((problem.message, label, say::confirmed(request))))
                }
                None => e.report(&problem.message),
            },
        }
    });
}

#[component]
fn Asking() -> impl IntoView {
    let e = editor();
    let question = expect_context::<Question>().0;
    view! {
        {move || question.get().map(|(text, label, again)| view! {
            <div class="notice asking">
                <span>{text}</span>
                <button class="b box" on:click=move |_| { question.set(None); take_back(e, again.clone()) }>{label}</button>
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

/// "since 3:14 pm" or, for another day, the date. The clock of this computer, as seen by the page.
fn since(seconds: u64) -> String {
    let when = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(seconds as f64 * 1000.0));
    let same_day = js_sys::Date::new_0().to_date_string() == when.to_date_string();
    if same_day {
        format!(
            "since {}",
            say::clock_12(when.get_hours(), when.get_minutes())
        )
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
    let remove = connection.id.clone();
    view! {
        <div class="row allowed">
            <span class="name">{connection.name.clone()}</span>
            <span class="dim num">{since(connection.since)}</span>
            <button class="b box" title="Cut this Claude off. It has to ask again to come back." on:click=move |_| e.send(Request::Assistant(AssistantOrder::Remove { connection: remove.clone() }))>"Disconnect"</button>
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
    let hints = Memo::new(move |_| e.history.with(say::undo_hints));
    let undo_title = move || match hints.get().0 {
        Some(hint) => format!("{hint} (Ctrl+Z)"),
        None => "Nothing to undo".to_string(),
    };
    let redo_title = move || match hints.get().1 {
        Some(hint) => format!("{hint} (Ctrl+Shift+Z)"),
        None => "Nothing to redo".to_string(),
    };
    view! {
        <header>
            <h1>{move || e.project.read().name.clone()}</h1>
            <span class="dim">{move || if e.connected.get() { "" } else { "Connecting" }}</span>
            <span class="dim hint">{move || hints.get().0.unwrap_or_default()}</span>
            <button class="b box" title=undo_title disabled=nothing_to_undo on:click=move |_| e.send(Request::Undo)><Picture icon=Icon::Undo/>"Undo"</button>
            <button class="b box" title=redo_title disabled=nothing_to_redo on:click=move |_| e.send(Request::Redo)><Picture icon=Icon::Redo/>"Redo"</button>
        </header>
    }
}

/// Puts text on the clipboard. Asked of the page by name, because web-sys keeps this call behind a flag.
fn copy_text(text: &str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let write = js_sys::Reflect::get(&window, &"navigator".into())
        .and_then(|navigator| js_sys::Reflect::get(&navigator, &"clipboard".into()))
        .and_then(|clipboard| {
            let function = js_sys::Reflect::get(&clipboard, &"writeText".into())?;
            let function: js_sys::Function = function.into();
            function.call1(&clipboard, &text.into())
        });
    // A page that may not use the clipboard just does nothing: the address can still be selected by hand.
    drop(write);
}

/// Ends Claude's script, and the export it started, if one is running. Stop leaves Claude paused until the
/// person presses Continue, as SPEC 6.6 says: Stop and Pause do the same thing.
fn stop_claude(e: Editor) {
    e.send(Request::Assistant(AssistantOrder::Stop));
    for job in e.jobs.get_untracked() {
        let running = matches!(job.kind, JobKind::Export { .. })
            && matches!(
                job.state,
                JobState::Waiting | JobState::Running | JobState::Paused
            );
        if running {
            e.send(Request::CancelJob { job: job.id });
        }
    }
}

#[component]
fn ClaudePart() -> impl IntoView {
    let e = editor();
    view! {
        <section class="claude-part">
            <h2>"Claude"</h2>
            <div class="body">
                {move || match e.assistant.get() {
                    None => view! { <p class="quiet">"This copy has no Claude built in."</p> }.into_any(),
                    Some(status) => {
                        let export = e.jobs.with(|jobs| say::running_export(jobs));
                        let dot = match &status.state {
                            _ if export.is_some() => "dot on",
                            AssistantState::NotConnected | AssistantState::Paused => "dot",
                            AssistantState::Connected => "dot ready",
                            AssistantState::Working { .. } => "dot on",
                            AssistantState::Failed => "dot bad",
                        };
                        let line = say::claude_line(&status.state, export.as_ref());
                        // A connection that is listed while Claude is not connected is old news: do not offer to cut it off.
                        let allowed: Vec<Connection> = if status.state == AssistantState::NotConnected { Vec::new() } else { status.connections.iter().filter(|c| c.allowed).cloned().collect() };
                        let paused = status.state == AssistantState::Paused;
                        // Stop also ends an export that Claude started, which is not part of its script.
                        let working = matches!(status.state, AssistantState::Working { .. }) || export.is_some();
                        view! {
                            <div class="claude">
                                <i class=dot></i>
                                <span class="grow" style="flex:1">{line}</span>
                                <button class="b box" title="End what Claude is doing now. Nothing it has not finished is kept. Claude then waits until you press Continue." disabled=!working on:click=move |_| stop_claude(e)><Picture icon=Icon::Close/>"Stop"</button>
                                <button class="b box" title=if paused { "Let Claude change things again" } else { "Hold Claude: it can look, but not change anything, until you press Continue. Stop also ends what it is doing now." } on:click=move |_| e.send(Request::Assistant(if paused { AssistantOrder::Continue } else { AssistantOrder::Pause }))>
                                    {if paused { "Continue" } else { "Pause" }}
                                </button>
                            </div>
                            {(!allowed.is_empty()).then(|| view! {
                                <div class="rows">
                                    {allowed.into_iter().map(|c| view! { <Allowed connection=c/> }).collect_view()}
                                </div>
                            })}
                            {status.result.map(|r| view! { <p class="quiet">"Last job: " {r}</p> })}
                            <p class="dim address" title="Add this address as a connector in Claude">
                                "Connector address: " <code>{status.address.clone()}</code>
                                <button class="b box" title="Copy the address, then paste it into Claude" on:click=move |_| copy_text(&status.address)><Picture icon=Icon::Copy/>"Copy"</button>
                            </p>
                        }
                            .into_any()
                    }
                }}
            </div>
        </section>
    }
}

/// The media being played in the window's own player: a video, a sound or a picture.
#[derive(Clone, Copy)]
struct Playing(RwSignal<Option<editor_core::MediaId>>);

#[component]
fn MediaPart() -> impl IntoView {
    let e = editor();
    let playing = Playing(RwSignal::new(None));
    provide_context(playing);
    let over = move || e.files_over.get().is_some();
    let drop_text = move || match e.files_over.get() {
        Some(spot) if spot.names.len() > 1 => format!("Let go to add {} files", spot.names.len()),
        Some(_) => "Let go to add the file".to_string(),
        None => "Drop files here, paste a picture (Ctrl+V), or".to_string(),
    };
    // A problem that every file shares, such as a missing speech model, is said once, not on every row.
    let problems = move || {
        let all: Vec<String> = e.media.with(|all| {
            all.values()
                .filter_map(|s| match &s.words {
                    WordsStatus::Failed { message } => Some(message.clone()),
                    _ => None,
                })
                .collect()
        });
        say::problems_once(&all)
    };
    // The app's own sounds that Claude placed are not the person's files: leave them out of the list.
    let persons_media = move || {
        let app_sounds: Vec<MediaId> = e
            .media
            .with(|all| all.values().filter(|s| s.app_sound).map(|s| s.id).collect());
        e.project.with(|p| {
            p.media
                .iter()
                .filter(|m| !app_sounds.contains(&m.id))
                .cloned()
                .collect::<Vec<_>>()
        })
    };
    view! {
        <section class="media">
            <h2>"Media" <span class="num">{move || persons_media().len()}</span></h2>
            <div class="body">
                <div class="drop" class:over=over>
                    <span>{drop_text}</span>
                    <button class="b box" on:click=move |_| add_files(e, ImportTo::List)>"Choose files"</button>
                </div>
                <For each=problems key=|p| p.clone() let(problem)>
                    <p class="problem"><Picture icon=Icon::Warning/><span>{problem}</span></p>
                </For>
                <Player/>
                <div class="rows">
                    <For each=persons_media key=|m| (m.id, m.path.clone()) let(m)>
                        {
                            let id = m.id;
                            let (kind, length) = say::describe(&m.kind);
                            let thumb = say::thumb_address(id, &m.kind);
                            let status = move || e.media.with(|all| all.get(&id).cloned());
                            let has_sound = m.kind.has_sound();
                            let tag = kind.to_lowercase();
                            view! {
                                <div class="row media-row">
                                    <span class=format!("thumb {tag}")>
                                        {thumb.map(|src| view! { <img src=src loading="lazy" alt=""/> })}
                                    </span>
                                    <span class="info">
                                        <span class="name" title=m.path.clone()>{m.name.clone()}</span>
                                        <span class="sub">
                                            <span class="kind">{kind}</span>
                                            <span class="num">{length}</span>
                                            {move || media_state(e, id, has_sound, status())}
                                        </span>
                                    </span>
                                    <button class="b box" title="Play it here" on:click=move |_| playing.0.set(Some(id))><Picture icon=Icon::Play/>"Play"</button>
                                    <button class="b box" title="Take it out of the project. Refused while it is used in an edit." on:click=move |_| {
                                        if playing.0.get_untracked() == Some(id) {
                                            playing.0.set(None);
                                        }
                                        // Asks again by a question next to the list when the file is in use.
                                        take_back(e, Request::Edit {
                                            title: "take out a file".into(),
                                            commands: vec![Command::RemoveMedia { media: id, with_clips: false }],
                                        });
                                    }>"Take out"</button>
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

/// Plays the chosen media where it can be seen, above the list.
#[component]
fn Player() -> impl IntoView {
    let e = editor();
    let playing = expect_context::<Playing>().0;
    view! {
        {move || {
            let id = playing.get()?;
            let item = e.project.read().media.iter().find(|m| m.id == id).cloned()?;
            let source = address::original(id);
            let player = match item.kind {
                MediaKind::Video { .. } => view! { <video controls=true src=source></video> }.into_any(),
                MediaKind::Sound { .. } => view! { <audio controls=true src=source></audio> }.into_any(),
                _ => view! { <img class="big" src=address::still(id, editor_core::Ticks::ZERO, 960) alt=""/> }.into_any(),
            };
            Some(view! {
                <div class="player">
                    <div class="player-bar">
                        <span class="name">{item.name.clone()}</span>
                        <button class="b box" on:click=move |_| playing.set(None)><Picture icon=Icon::Close/>"Close"</button>
                    </div>
                    {player}
                </div>
            })
        }}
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
    // The whole message is in the tooltip. The row only gets a few words, so the name always has room.
    let words = match status.words {
        _ if !has_sound => view! { <span></span> }.into_any(),
        WordsStatus::Working { percent } => {
            view! { <span class="dim">{format!("words {percent}%")}</span> }.into_any()
        }
        WordsStatus::Partial { percent } => {
            view! { <span class="dim">{format!("words {percent}%")}</span> }.into_any()
        }
        WordsStatus::Done => view! { <span class="dim">"words ready"</span> }.into_any(),
        WordsStatus::NoSpeech => view! { <span class="dim">"no speech"</span> }.into_any(),
        WordsStatus::Failed { message } => view! {
            <span class="bad" title=say::tidy_message(&message)>{say::words_badge(&message)}</span>
        }
        .into_any(),
        WordsStatus::NotStarted => view! { <span></span> }.into_any(),
    };
    let ready = status.ready;
    view! {
        {words}
        {(ready < 100).then(|| view! { <span class="bar" title="Getting ready"><i style=format!("width:{ready}%")></i></span> })}
    }
    .into_any()
}

#[component]
fn ChangesPart() -> impl IntoView {
    let e = editor();
    let warnings = move || {
        let all: Vec<Option<String>> = e
            .review
            .with(|rows| rows.iter().map(|r| r.warning.clone()).collect());
        say::warnings_once(&all)
    };
    view! {
        <Show when=move || e.assistant.get().is_some() && !e.review.read().is_empty()>
            <section class="changes">
                <h2>
                    <span class="grow">"What Claude changed"</span>
                    <button class="b box" title="Accept everything Claude changed as it is now. Nothing is changed." on:click=move |_| e.send(Request::KeepAll)><Picture icon=Icon::Check/>"Keep all changes"</button>
                    <button class="b box" title="Undo everything Claude changed" on:click=move |_| take_back(e, Request::UndoAllByClaude { even_mine: false })><Picture icon=Icon::BringBack/>"Undo all Claude's changes"</button>
                </h2>
                <div class="body">
                    <div class="rows">
                        <For each=move || e.review.get() key=|r| (r.id, r.undone) let(row)>
                            {
                                let id = row.id;
                                let undone = row.undone;
                                let button = say::change_button(row.kind, undone);
                                view! {
                                    <div class="row changes" class:undone=undone>
                                        <i class="mark"></i>
                                        <span class="info">
                                            <span class="name" title=row.words.clone()>{row.title.clone()}</span>
                                            {(!row.words.is_empty()).then(|| view! { <span class="sub dim">"\u{201c}" {row.words.clone()} "\u{201d}"</span> })}
                                            {row.also.clone().map(|also| view! { <span class="sub dim">{also}</span> })}
                                        </span>
                                        {row.warning.clone().map(|w| view! { <span class="flag" title=w>"Check this"</span> })}
                                        <button class="b box" on:click=move |_| e.send(if undone { Request::RedoChange { row: id } } else { Request::UndoChange { row: id } })>
                                            <Picture icon=Icon::BringBack/>{button}
                                        </button>
                                    </div>
                                }
                            }
                        </For>
                    </div>
                    <For each=warnings key=|w| w.clone() let(warning)>
                        <p class="problem"><Picture icon=Icon::Warning/><span>{warning.0.clone()}{(warning.1 > 1).then(|| format!(" (in {} places)", warning.1))}</span></p>
                    </For>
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
    let player = NodeRef::<leptos::html::Div>::new();
    // The video opens at the top of this card, so bring the card into view when one is chosen.
    Effect::new(move |_| {
        if chosen.get().is_some()
            && let Some(div) = player.get()
        {
            div.scroll_into_view();
        }
    });
    // Asked again whenever the jobs change. The engine writes a new video into the list a moment after
    // the job is done, so one question can come back too early: keep asking until the list has it.
    let round = RwSignal::new(0u32);
    Effect::new(move |_| {
        e.jobs.track();
        e.connected.track();
        let mine = round.get_untracked() + 1;
        round.set(mine);
        spawn_local(async move {
            for wait in [0, 300, 600, 1000, 2000, 3000, 4000] {
                if wait > 0 {
                    gloo_timers::future::TimeoutFuture::new(wait).await;
                }
                if round.get_untracked() != mine {
                    return; // A newer list of jobs has its own round.
                }
                if let Ok(Reply::Finished(all)) = ask(Request::Finished).await {
                    finished.set(all);
                }
                let behind = e.jobs.with_untracked(|jobs| {
                    finished.with_untracked(|f| say::finished_is_behind(jobs, f))
                });
                if !behind {
                    return;
                }
            }
        });
    });
    let running = move || {
        e.jobs
            .get()
            .into_iter()
            .filter(|j| say::running_export(std::slice::from_ref(j)).is_some())
            .collect::<Vec<_>>()
    };
    view! {
        <section class="finished">
            <h2>"Finished videos" <span class="num">{move || finished.read().len()}</span></h2>
            <div class="body">
                <For each=running key=|j| (j.id, j.percent) let(job)>
                    <div class="row exporting">
                        <span class="name">{format!("Exporting {}", say::export_name(&job.title))}</span>
                        <span class="bar"><i style=format!("width:{}%", job.percent)></i></span>
                        <span class="dim num">{format!("{}%", job.percent)}</span>
                        <button class="b box" on:click=move |_| e.send(Request::CancelJob { job: job.id })>"Cancel"</button>
                    </div>
                </For>
                <div node_ref=player>
                    {move || chosen.get().map(|id| view! { <video controls=true src=address::finished(id)></video> })}
                </div>
                <div class="rows">
                    <For each=move || finished.get() key=|v| (v.id, v.missing) let(video)>
                        {
                            let id = video.id;
                            let (path, path2) = (video.path.clone(), video.path.clone());
                            let length = video.length.map(say::length_text).unwrap_or_default();
                            view! {
                                <div class="row finished-row" class:chosen=move || chosen.get() == Some(id)>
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
                <button class="b icon" title="Close" aria-label="Close" on:click=move |_| e.notice.set(None)><Picture icon=Icon::Close/></button>
            </div>
        })}
        // Refusals and import notes stay until the person closes each one.
        <div class="problems">
            <For each=move || e.problems.get() key=|text| text.clone() let(text)>
                {
                    let closing = text.clone();
                    view! {
                        <div class="notice problem">
                            <span>{text}</span>
                            <button class="b icon" title="Close" aria-label="Close" on:click=move |_| e.problems.update(|all| all.retain(|t| *t != closing))><Picture icon=Icon::Close/></button>
                        </div>
                    }
                }
            </For>
        </div>
    }
}
