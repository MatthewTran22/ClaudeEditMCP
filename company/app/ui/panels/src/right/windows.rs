//! Everything that floats over the editor: menus, windows, the question after a refusal and the
//! problems that wait to be closed.

use editor_core::Command;
use editor_core::layout::lay_out;
use editor_messages::{
    AssistantOrder, AssistantState, ExportOrder, ExportSize, FinishedVideo, JobKind, JobState,
    RecentProject, Reply, Request,
};
use editor_ui_kit::on_window;
use editor_ui_kit::{Icon, Picture};
use editor_ui_state::{Dialog, editor};
use leptos::prelude::*;
use leptos::task::spawn_local;

use super::kit::{Frame, Local, MenuKind, Window, copy_text, finished_now, take_back};
use super::say;

#[component]
pub fn Overlays() -> impl IntoView {
    let e = editor();
    let local = Local::get();
    // Esc closes whatever floats, one thing at a time, innermost first.
    on_window(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape"
            && (local.menu.get_untracked().is_some()
                || local.window.get_untracked().is_some()
                || local.question.get_untracked().is_some()
                || e.dialog.get_untracked().is_some()
                || local.full.get_untracked())
        {
            local.close_all();
        }
    });
    // "Find file..." is the engine's own window: there is nothing to draw here.
    Effect::new(move |_| {
        if let Some(Dialog::Relink(media)) = e.dialog.get() {
            e.dialog.set(None);
            e.send(Request::FindFile { media, path: None });
        }
    });
    view! {
        <Menus/>
        <Windows/>
        <Asking/>
        <Problems/>
        <AllowQuestion/>
    }
}

/// What the question says when a new Claude asks. Plain words, and the name is shown as text only.
pub fn allow_text(name: &str) -> (String, &'static str) {
    (
        format!("{name} wants to use your editor."),
        "If you allow it, it can read and change this project. It can never permanently delete anything, and your original files are never changed.",
    )
}

/// A new Claude asks: in the middle of the window, over everything, until the person answers. Nothing
/// the Claude asks for runs before that. The first button is "Don't allow", the one the kit's window
/// puts the focus on, so that Enter or Space pressed by accident does not allow. Esc and the close
/// button also mean no.
#[component]
fn AllowQuestion() -> impl IntoView {
    let e = editor();
    // A memo, so that Claude's progress does not rebuild the window (and its focus) while it is open.
    let waiting = Memo::new(move |_| {
        e.assistant.get().and_then(|a| {
            a.connections
                .into_iter()
                .find(|c| !c.allowed)
                .map(|c| (c.id, c.name))
        })
    });
    let answer = move |allow: bool| {
        if let Some((connection, _)) = waiting.get_untracked() {
            e.send(Request::Assistant(if allow {
                AssistantOrder::Allow { connection }
            } else {
                AssistantOrder::Remove { connection }
            }));
        }
    };
    view! {
        {move || waiting.get().map(|(_, name)| {
            let (who, what) = allow_text(&name);
            view! {
                <div class="allow">
                    <Frame title="Claude is asking" close=move || answer(false)>
                        <div class="in">
                            <p><strong>{who}</strong></p>
                            <p>{what}</p>
                        </div>
                        <footer>
                            <button class="b" on:click=move |_| answer(false)>"Don't allow"</button>
                            <button class="b box" on:click=move |ev| {
                                // Only a real click or key by the person: a script that clicks buttons does not allow.
                                if ev.is_trusted() { answer(true) }
                            }>"Allow"</button>
                        </footer>
                    </Frame>
                </div>
            }
        })}
    }
}

/// One line of a menu.
#[component]
fn Item(
    #[prop(into)] label: Signal<String>,
    #[prop(optional, into)] disabled: Signal<bool>,
    on_click: impl Fn() + 'static,
) -> impl IntoView {
    let local = Local::get();
    view! {
        <button disabled=move || disabled.get() on:click=move |_| { local.menu.set(None); on_click() }>{move || label.get()}</button>
    }
}

#[component]
fn Menus() -> impl IntoView {
    let e = editor();
    let local = Local::get();
    let shown = move || {
        let open = local.menu.get();
        let history = open.is_none() && e.dialog.get() == Some(Dialog::History);
        match (open, history) {
            (Some(m), _) => Some(m),
            (None, true) => Some(super::kit::OpenMenu {
                kind: MenuKind::History,
                x: 150.0,
                y: 38.0,
            }),
            _ => None,
        }
    };
    view! {
        {move || shown().map(|m| {
            let width = web_sys::window().and_then(|w| w.inner_width().ok()).and_then(|w| w.as_f64()).unwrap_or(1440.0);
            let style = format!("left: {}px; top: {}px", m.x.min(width - 330.0).max(4.0), m.y);
            let body = match m.kind {
                MenuKind::Project => view! { <ProjectMenu/> }.into_any(),
                MenuKind::Claude => view! { <ClaudeMenu/> }.into_any(),
                MenuKind::History => view! { <HistoryMenu/> }.into_any(),
            };
            view! {
                <div class="catch" on:click=move |_| local.close_all()></div>
                <div class="menu" role="menu" style=style>{body}</div>
            }
        })}
    }
}

#[component]
fn ProjectMenu() -> impl IntoView {
    let e = editor();
    let local = Local::get();
    let recent = RwSignal::new(Vec::<RecentProject>::new());
    spawn_local(async move {
        if let Ok(Reply::Recent(all)) = editor_ui_state::ask(Request::RecentProjects).await {
            recent.set(all);
        }
    });
    let others = move || {
        let here = e.folder.get_untracked();
        recent
            .get()
            .into_iter()
            .filter(|r| r.folder != here)
            .take(5)
            .collect::<Vec<_>>()
    };
    let older_count = move || {
        e.project
            .with(|p| editor_ui_state::edits::older_edits(p, e.open_timeline.get()).len())
    };
    view! {
        <Item label="New project" on_click=move || e.send(Request::NewProject { name: "New project".into() })/>
        <Item label="Open project..." on_click=move || e.send(Request::OpenProject { folder: None })/>
        <For each=others key=|r| r.folder.clone() let(r)>
            {
                let folder = r.folder.clone();
                view! { <Item label=format!("Recent: {}", r.name) on_click=move || e.send(Request::OpenProject { folder: Some(folder.clone()) })/> }
            }
        </For>
        <hr/>
        <Item label="Rename..." on_click=move || local.open_window(Window::Rename)/>
        <Item label="Show in folder" on_click=move || e.send(Request::ShowInFolder { path: e.folder.get_untracked() })/>
        <Item label="Finished videos..." on_click=move || local.open_window(Window::Finished)/>
        <Item label=Signal::derive(move || format!("Older edits ({})...", older_count()))
            disabled=Signal::derive(move || older_count() == 0) on_click=move || local.open_window(Window::Older)/>
        <Item label="Bin..." on_click=move || local.open_window(Window::Bin)/>
        <Item label="How to connect Claude..." disabled=Signal::derive(move || e.assistant.read().is_none()) on_click=move || local.open_window(Window::Connect)/>
    }
}

#[component]
fn ClaudeMenu() -> impl IntoView {
    let e = editor();
    let local = Local::get();
    let paused = move || {
        e.assistant
            .read()
            .as_ref()
            .is_some_and(|a| a.state == AssistantState::Paused)
    };
    let allowed = move || {
        e.assistant
            .get()
            .map(|a| {
                a.connections
                    .into_iter()
                    .filter(|c| c.allowed)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    view! {
        <Item label=Signal::derive(move || if paused() { "Let Claude continue" } else { "Pause Claude" }.to_string())
            on_click=move || e.send(Request::Assistant(if paused() { AssistantOrder::Continue } else { AssistantOrder::Pause }))/>
        <Item label="How to connect" on_click=move || local.open_window(Window::Connect)/>
        <Item label="Finished videos..." on_click=move || local.open_window(Window::Finished)/>
        <hr/>
        <For each=allowed key=|c| c.id.clone() let(c)>
            {
                let id = c.id.clone();
                view! { <Item label=format!("Disconnect {}", c.name) on_click=move || e.send(Request::Assistant(AssistantOrder::Remove { connection: id.clone() }))/> }
            }
        </For>
    }
}

/// "14:02" from seconds since 1970, on this computer's clock.
fn time_of(seconds: u64) -> String {
    let when = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(seconds as f64 * 1000.0));
    say::clock_24(when.get_hours(), when.get_minutes())
}

#[component]
fn HistoryMenu() -> impl IntoView {
    let e = editor();
    let steps = move || {
        e.history.with(|h| {
            let mut all: Vec<_> = h
                .steps
                .iter()
                .rev()
                .map(|s| (s.clone(), s.number > h.now, s.number == h.now))
                .collect();
            all.push((
                editor_messages::HistoryStep {
                    number: 0,
                    by: editor_core::Author::Person,
                    title: "Beginning".into(),
                    time: 0,
                },
                false,
                h.now == 0,
            ));
            all
        })
    };
    view! {
        <For each=steps key=|(s, later, now)| (s.number, *later, *now) let((s, later, now))>
            {
                let number = s.number;
                let (who, mark) = match s.by {
                    editor_core::Author::Claude => ("Claude", true),
                    editor_core::Author::Person => ("You", false),
                };
                view! {
                    <button class:later=later class:now=now on:click=move |_| { Local::get().close_all(); e.send(Request::GoToStep { step: number }) }>
                        <span class="when">{if number == 0 { String::new() } else { time_of(s.time) }}</span>
                        <span class="who">{mark.then(|| view! { <i class="mark"></i> })}{if number == 0 { "" } else { who }}</span>
                        <span>{s.title.clone()}</span>
                    </button>
                }
            }
        </For>
    }
}

#[component]
fn Windows() -> impl IntoView {
    let e = editor();
    let local = Local::get();
    view! {
        {move || match (e.dialog.get(), local.window.get()) {
            (Some(Dialog::Export), _) => Some(view! { <ExportWindow/> }.into_any()),
            (Some(Dialog::RemoveMedia(media)), _) => Some(view! { <RemoveWindow media=media/> }.into_any()),
            (_, Some(Window::Connect)) => Some(view! { <ConnectWindow/> }.into_any()),
            (_, Some(Window::Finished)) => Some(view! { <FinishedWindow/> }.into_any()),
            (_, Some(Window::Bin)) => Some(view! { <BinWindow/> }.into_any()),
            (_, Some(Window::Older)) => Some(view! { <OlderWindow/> }.into_any()),
            (_, Some(Window::Rename)) => Some(view! { <RenameWindow/> }.into_any()),
            _ => None,
        }}
    }
}

#[component]
fn RenameWindow() -> impl IntoView {
    let e = editor();
    let close = move || Local::get().close_all();
    let name = RwSignal::new(e.project.get_untracked().name.clone());
    let go = move || {
        let new = name.get_untracked().trim().to_string();
        if !new.is_empty() {
            e.edit("Rename project", vec![Command::RenameProject { name: new }]);
        }
        close();
    };
    view! {
        <Frame title="Rename project" close=close>
            <div class="in">
                <input class="value left" aria-label="Project name" prop:value=move || name.get()
                    on:input=move |ev| name.set(event_target_value(&ev))
                    on:keydown=move |ev| if ev.key() == "Enter" { go() }/>
            </div>
            <footer><button class="b box" on:click=move |_| go()>"Rename"</button><button class="b" on:click=move |_| close()>"Cancel"</button></footer>
        </Frame>
    }
}

#[component]
fn RemoveWindow(media: editor_core::MediaId) -> impl IntoView {
    let e = editor();
    let close = move || Local::get().close_all();
    let name = e
        .project
        .read_untracked()
        .media(media)
        .map(|m| m.name.clone())
        .unwrap_or_default();
    view! {
        <Frame title="Remove from project" close=close>
            <div class="in"><p>{format!("Remove {name} from the project? Clips made from it are kept only if it is not in use.")}</p></div>
            <footer>
                <button class="b box" on:click=move |_| {
                    close();
                    // A file that is in use is refused with a question: "Remove it and the clips".
                    take_back(Request::Edit { title: "Remove file".into(), commands: vec![Command::RemoveMedia { media, with_clips: false }] });
                }>"Remove"</button>
                <button class="b" on:click=move |_| close()>"Cancel"</button>
            </footer>
        </Frame>
    }
}

#[component]
fn ConnectWindow() -> impl IntoView {
    let e = editor();
    let close = move || Local::get().close_all();
    let address = move || e.assistant.get().map(|a| a.address).unwrap_or_default();
    let connected = move || {
        e.assistant
            .get()
            .is_some_and(|a| a.connections.iter().any(|c| c.allowed))
    };
    let allowed = move || {
        e.assistant
            .get()
            .map(|a| {
                a.connections
                    .into_iter()
                    .filter(|c| c.allowed)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    let copied = RwSignal::new(false);
    view! {
        <Frame title="Connect Claude" close=close>
            <div class="in">
                <ol>
                    <li>"Copy this address. " <code>{address}</code> " "
                        <button class="b box" on:click=move |_| { copy_text(&address()); copied.set(true); }>
                            <Picture icon=Icon::Copy/>{move || if copied.get() { "Copied" } else { "Copy" }}
                        </button>
                    </li>
                    <li>"Add it to Claude as a connector."</li>
                    <li>"Ask Claude: \"What's in my project?\""</li>
                </ol>
                <Show when=connected>
                    <p class="ok"><Picture icon=Icon::Check/>" Claude has connected."</p>
                </Show>
                <For each=allowed key=|c| c.id.clone() let(c)>
                    {
                        let id = c.id.clone();
                        view! {
                            <div class="ask"><span>{c.name.clone()}</span>
                                <button class="b box" title="Cut this Claude off. It has to ask again to come back."
                                    on:click=move |_| e.send(Request::Assistant(AssistantOrder::Remove { connection: id.clone() }))>"Disconnect"</button>
                            </div>
                        }
                    }
                </For>
            </div>
        </Frame>
    }
}

#[component]
fn FinishedWindow() -> impl IntoView {
    let e = editor();
    let close = move || Local::get().close_all();
    let finished = RwSignal::new(Vec::<FinishedVideo>::new());
    Effect::new(move |_| {
        e.jobs.track();
        spawn_local(finished_now(finished));
    });
    view! {
        <Frame title="Finished videos" close=close>
            <div class="in">
                <Show when=move || finished.read().is_empty()><p class="none">"Nothing exported yet."</p></Show>
                <div class="list" hidden=move || finished.read().is_empty()>
                    <For each=move || finished.get() key=|v| (v.id, v.missing) let(v)>
                        {
                            let (open, show) = (v.path.clone(), v.path.clone());
                            let length = v.length.map(|l| say::clock_seconds(l.seconds())).unwrap_or_default();
                            view! {
                                <label>
                                    <span title=v.path.clone()>{v.name.clone()}</span>
                                    <span class="num">{if v.missing { "File is gone".to_string() } else { length }}</span>
                                    <button class="b" disabled=v.missing on:click=move |_| e.send(Request::OpenFile { path: open.clone() })>"Play"</button>
                                    <button class="b" disabled=v.missing on:click=move |_| e.send(Request::ShowInFolder { path: show.clone() })>"Show in folder"</button>
                                </label>
                            }
                        }
                    </For>
                </div>
            </div>
        </Frame>
    }
}

#[component]
fn BinWindow() -> impl IntoView {
    let e = editor();
    let close = move || Local::get().close_all();
    let sure = RwSignal::new(false);
    let bin = move || {
        e.project
            .read()
            .bin
            .iter()
            .map(|b| (b.timeline.id, b.timeline.name.clone(), b.by, b.time))
            .collect::<Vec<_>>()
    };
    view! {
        <Frame title="Bin" close=close>
            <div class="in">
                <Show when=move || bin().is_empty()><p class="none">"The bin is empty. Deleted edits wait here."</p></Show>
                <div class="list" hidden=move || bin().is_empty()>
                    <For each=bin key=|b| b.0 let((id, name, by, time))>
                        <label>
                            <span>{name}</span>
                            <span class="num">{format!("{} {}", if by == editor_core::Author::Claude { "Claude" } else { "You" }, time_of(time))}</span>
                            <button class="b box" on:click=move |_| e.edit("Restore edit", vec![Command::RestoreTimeline { timeline: id }])>"Restore"</button>
                        </label>
                    </For>
                </div>
            </div>
            <footer>
                <Show when=move || !bin().is_empty() && !sure.get()>
                    <button class="b" on:click=move |_| sure.set(true)>"Empty bin..."</button>
                </Show>
                <Show when=move || sure.get()>
                    <span>"Empty the bin for good? This cannot be undone."</span>
                    <button class="b box" on:click=move |_| { sure.set(false); e.edit("Empty bin", vec![Command::EmptyBin]) }>"Empty bin"</button>
                    <button class="b" on:click=move |_| sure.set(false)>"Cancel"</button>
                </Show>
            </footer>
        </Frame>
    }
}

/// The other edits of an old project: open one instead (it becomes the project's edit) or move it to the
/// bin. Nothing here deletes for good.
#[component]
fn OlderWindow() -> impl IntoView {
    let e = editor();
    let close = move || Local::get().close_all();
    let older = move || {
        e.project
            .with(|p| editor_ui_state::edits::older_edits(p, e.open_timeline.get()))
    };
    view! {
        <Frame title="Older edits" close=close>
            <div class="in">
                <Show when=move || older().is_empty()><p class="none">"There are no older edits."</p></Show>
                <div class="list" hidden=move || older().is_empty()>
                    <For each=older key=|o| o.0 let((id, name))>
                        <label>
                            <span>{name}</span>
                            <button class="b box" on:click=move |_| {
                                // It goes to the end of the list, where the project's edit lives.
                                let last = e.project.read_untracked().timelines.len().saturating_sub(1);
                                e.edit("Open older edit", vec![Command::MoveTimeline { timeline: id, to: last }]);
                                e.open_timeline.set(id);
                            }>"Open this one instead"</button>
                            <button class="b" on:click=move |_| e.edit("Move edit to the bin", vec![Command::DeleteTimeline { timeline: id }])>"Move to bin"</button>
                        </label>
                    </For>
                </div>
            </div>
        </Frame>
    }
}

#[component]
fn ExportWindow() -> impl IntoView {
    let e = editor();
    let close = move || Local::get().close_all();
    let open = e.open_timeline.get_untracked();
    // The project has one edit: that is what is exported.
    let chosen = Memo::new(move |_| vec![open]);
    let name = RwSignal::new(say::file_name(&e.timeline.get_untracked().name));
    let folder = RwSignal::new(format!("{}/exports", e.folder.get_untracked()));
    let size = RwSignal::new(ExportSize::P1080);
    let black = RwSignal::new(false);
    let missing = Memo::new(move |_| {
        e.media
            .with(|all| all.values().filter(|m| m.missing && !m.app_sound).count())
    });
    let raw = Memo::new(move |_| say::raw_warning(e.timeline.read().raw_left().seconds()));
    // Captions on, and footage whose words nobody has made: the captions would be missing there.
    let words_missing = Memo::new(move |_| {
        let (project, statuses) = (e.project.get(), e.media.get());
        let open_id = chosen.get();
        project
            .timelines
            .iter()
            .filter(|t| open_id.contains(&t.id) && t.captions.on)
            .flat_map(|t| say::words_missing(&project, t, &statuses))
            .collect::<Vec<_>>()
    });
    let summary = move || {
        let lengths: Vec<f64> = e.project.with(|p| {
            chosen
                .get()
                .iter()
                .filter_map(|id| p.timeline(*id))
                .map(|t| lay_out(t).length.seconds(t.rate))
                .collect()
        });
        let line = say::export_summary(&lengths);
        match raw.get() {
            Some(raw) => format!("{line}. {raw}"),
            None => line,
        }
    };
    let count = move || chosen.read().len();
    let several = move || false;
    let go = move || {
        let timelines = chosen.get_untracked();
        if timelines.is_empty() {
            return;
        }
        e.send(Request::Export {
            order: ExportOrder {
                timelines,
                name: say::file_name(&name.get_untracked()),
                folder: folder.get_untracked(),
                size: size.get_untracked(),
                without_missing: black.get_untracked(),
                stretch: None,
                upscale: false,
            },
        });
        // The window stays: it shows how far the export is, and the file when it is ready.
    };
    let running = move || {
        e.jobs
            .get()
            .into_iter()
            .filter(|j| {
                matches!(j.kind, JobKind::Export { .. }) && !matches!(j.state, JobState::Cancelled)
            })
            .collect::<Vec<_>>()
    };
    view! {
        <Frame title="Export" close=close>
            <div class="in">
                <For each=running key=|j| (j.id, j.percent, format!("{:?}", j.state)) let(job)>
                    {
                        let (id, file) = (job.id, match &job.state { JobState::Done { file, .. } => file.clone(), _ => None });
                        let title = say::export_name(&job.title).to_string();
                        let (play, show) = (file.clone(), file.clone());
                        let line = match (&job.state, &file) {
                            (JobState::Done { .. }, Some(_)) => format!("{title} is ready."),
                            (JobState::Failed { message }, _) => format!("{title}: {message}"),
                            (JobState::Done { .. }, None) => format!("{title} is done."),
                            _ => format!("Exporting {title}, {}%{}", job.percent, job.seconds_left.map(|s| format!(", about {} left", say::clock_seconds(s as f64))).unwrap_or_default()),
                        };
                        let live = matches!(job.state, JobState::Waiting | JobState::Running | JobState::Paused);
                        view! {
                            <div class="ask exp"><span>{line}</span>
                                {live.then(|| view! { <button class="b" on:click=move |_| e.send(Request::CancelJob { job: id })>"Cancel"</button> })}
                                {play.map(|p| view! { <button class="b" on:click=move |_| e.send(Request::OpenFile { path: p.clone() })>"Play"</button> })}
                                {show.map(|p| view! { <button class="b" on:click=move |_| e.send(Request::ShowInFolder { path: p.clone() })>"Show in folder"</button> })}
                            </div>
                        }
                    }
                </For>
                <div class="ask"><span>"Name"</span>
                    <input class="value left" aria-label="Name" prop:value=move || name.get() disabled=several
                        on:input=move |ev| name.set(event_target_value(&ev))/></div>
                <div class="ask"><span>"Folder"</span>
                    <div class="pair" style="grid-template-columns: 1fr auto">
                        <input class="value left" aria-label="Folder" prop:value=move || folder.get() on:input=move |ev| folder.set(event_target_value(&ev))/>
                        <button class="b box" on:click=move |_| spawn_local(async move {
                            if let Some(Reply::Folder(Some(f))) = e.ask_or_tell(Request::PickFolder).await { folder.set(f); }
                        })>"Choose..."</button>
                    </div></div>
                <div class="ask"><span>"Size"</span>
                    <div class="choice">
                        {[(ExportSize::SameAsVideo, "Same as video"), (ExportSize::P1080, "1080p"), (ExportSize::P720, "720p")].into_iter().map(|(s, label)| view! {
                            <button aria-pressed=move || (size.get() == s).to_string() on:click=move |_| size.set(s)>{label}</button>
                        }).collect_view()}
                    </div></div>
                <Show when=move || !words_missing.read().is_empty()>
                    <div class="ask"><span></span><span class="pair">
                        {move || format!("Captions are on, but the words are not made yet for {}. They will be missing from the video.", say::words_missing_text(&e.project.read(), &words_missing.read()))}
                        <button class="b box" on:click=move |_| for (media, from, to) in words_missing.get_untracked() {
                            e.send(Request::GetWords { media, from: Some(from), to: Some(to) });
                        }>"Get the words"</button></span></div>
                </Show>
                <Show when=move || missing.get() != 0>
                    <div class="ask"><span></span><label class="pair"><input type="checkbox" class="check" on:change=move |ev| black.set(event_target_checked(&ev))/>
                        {move || format!("{} missing. Export without it (black).", if missing.get() == 1 { "1 file is".to_string() } else { format!("{} files are", missing.get()) })}</label></div>
                </Show>
            </div>
            <footer>
                <span>{summary}</span>
                <button class="b" on:click=move |_| close()>"Cancel"</button>
                <button class="b main" disabled=move || count() == 0 || (missing.get() != 0 && !black.get()) on:click=move |_| go()>
                    {move || if several() { format!("Export {} videos", count()) } else { "Export".to_string() }}
                </button>
            </footer>
        </Frame>
    }
}

/// "This also takes back 3 changes you made." with the button that says yes.
#[component]
fn Asking() -> impl IntoView {
    let local = Local::get();
    view! {
        {move || local.question.get().map(|(text, label, again)| view! {
            <div id="shade" on:click=move |_| local.question.set(None)>
                <div class="window" role="alertdialog" on:click=|ev| ev.stop_propagation()>
                    <div class="in"><p>{text}</p></div>
                    <footer>
                        <button class="b box" on:click=move |_| { local.question.set(None); take_back(again.clone()) }>{label}</button>
                        <button class="b" on:click=move |_| local.question.set(None)>"Cancel"</button>
                    </footer>
                </div>
            </div>
        })}
    }
}

/// Things that went wrong stay until the person closes them: a message that fades can be missed.
#[component]
fn Problems() -> impl IntoView {
    let e = editor();
    view! {
        <div id="problems">
            <For each=move || e.problems.get() key=|t| t.clone() let(text)>
                {
                    let closing = text.clone();
                    view! {
                        <div class="problem"><Picture icon=Icon::Warning/><span>{text}</span>
                            <button class="b icon" title="Close" aria-label="Close" on:click=move |_| e.problems.update(|all| all.retain(|t| *t != closing))><Picture icon=Icon::Close/></button>
                        </div>
                    }
                }
            </For>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::allow_text;

    #[test]
    fn the_question_says_who_asks_and_what_allowing_means() {
        let (who, what) = allow_text("test");
        assert_eq!(who, "test wants to use your editor.");
        assert!(what.contains("read and change this project"));
        assert!(what.contains("never permanently delete"));
        assert!(what.contains("originals") || what.contains("original files"));
    }
}
