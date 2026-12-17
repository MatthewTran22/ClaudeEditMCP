use editor_messages::{AssistantOrder, JobKind, JobState, Request, SaveState};
use editor_ui_kit::{Icon, IconButton, Picture};
use editor_ui_state::{Dialog, Tab, editor};
use leptos::prelude::*;

use super::kit::{Local, MenuKind, Window, take_back};
use super::say;

/// The top bar: project menu, Undo, Redo, History, the Claude slot, Saved and Export.
#[component]
pub fn TopBar() -> impl IntoView {
    let e = editor();
    let local = Local::get();
    let hints = Memo::new(move |_| e.history.with(say::undo_hints));
    let undo_title = move || match hints.get().0 {
        Some(hint) => format!("{hint} (Ctrl+Z)"),
        None => "Nothing to undo".to_string(),
    };
    let redo_title = move || match hints.get().1 {
        Some(hint) => format!("{hint} (Ctrl+Shift+Z)"),
        None => "Nothing to redo".to_string(),
    };
    let saved = move || match e.saved.get() {
        _ if !e.connected.get() => "Connecting".to_string(),
        SaveState::Saved => "Saved".to_string(),
        SaveState::Saving => "Saving".to_string(),
        SaveState::Failed { .. } => "Not saved".to_string(),
    };
    let export = Memo::new(move |_| e.jobs.with(|jobs| say::running_export(jobs)));
    window_event_listener(leptos::ev::keydown, move |k| {
        if editor_ui_kit::typing(&k) {
            return;
        }
        let ctrl = k.ctrl_key() || k.meta_key();
        let Some(key) = top_key(ctrl, k.shift_key(), &k.key().to_lowercase()) else {
            return;
        };
        k.prevent_default();
        let (undo, redo) = hints.get_untracked();
        match key {
            TopKey::Undo if undo.is_some() => e.send(Request::Undo),
            TopKey::Redo if redo.is_some() => e.send(Request::Redo),
            TopKey::Export
                if e.layout.read_untracked().length.0 > 0 || export.get_untracked().is_some() =>
            {
                e.dialog.set(Some(Dialog::Export))
            }
            _ => {}
        }
    });
    let export_words = move || match export.get() {
        Some((_, percent)) => format!("Export {percent}%"),
        None => "Export".to_string(),
    };
    view! {
        <header id="top">
            <button class="b project" title="Project" on:click=move |ev| local.open_menu(MenuKind::Project, &ev)>
                <span>{move || e.project.read().name.clone()}</span>
                <Picture icon=Icon::Down/>
            </button>
            <i class="sep"></i>
            <IconButton icon=Icon::Undo title=Signal::derive(undo_title) disabled=Signal::derive(move || hints.get().0.is_none()) on_click=move || e.send(Request::Undo)/>
            <IconButton icon=Icon::Redo title=Signal::derive(redo_title) disabled=Signal::derive(move || hints.get().1.is_none()) on_click=move || e.send(Request::Redo)/>
            <button class="b history" title="History" disabled=move || hints.get().0.is_none()
                on:click=move |ev| local.open_menu(MenuKind::History, &ev)>
                <Picture icon=Icon::History/><span>"History"</span>
            </button>
            <ClaudeSlot/>
            <span class="push"></span>
            <span class="saved">{saved}</span>
            <button class="b main" title="Export (Ctrl+E)" disabled=move || e.layout.read().length.0 == 0 && export.get().is_none()
                on:click=move |_| e.dialog.set(Some(Dialog::Export))>
                {export_words}
            </button>
        </header>
    }
}

/// The keys of the top bar's buttons, UX.md 7.4.
#[derive(Clone, Copy, Debug, PartialEq)]
enum TopKey {
    Undo,
    Redo,
    Export,
}

fn top_key(ctrl: bool, shift: bool, key: &str) -> Option<TopKey> {
    match (ctrl, shift, key) {
        (true, false, "z") => Some(TopKey::Undo),
        (true, true, "z") | (true, false, "y") => Some(TopKey::Redo),
        (true, false, "e") => Some(TopKey::Export),
        _ => None,
    }
}

/// Ends Claude's script, and the export it started, if one is running. Stop leaves Claude paused until
/// the person presses Continue.
fn stop_claude() {
    let e = editor();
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

/// The Claude slot. Fixed in width, so that no message pushes anything. Empty when built without Claude.
#[component]
fn ClaudeSlot() -> impl IntoView {
    let e = editor();
    let local = Local::get();
    let slot = Memo::new(move |_| {
        let export = e.jobs.with(|jobs| say::running_export(jobs));
        e.assistant
            .get()
            .map(|status| say::slot(&status, export.as_ref()))
    });
    let order = move |order: AssistantOrder| {
        move |_: leptos::ev::MouseEvent| e.send(Request::Assistant(order.clone()))
    };
    move || {
        let slot = slot.get()?;
        let wide = matches!(
            slot,
            say::Slot::Asking { .. }
                | say::Slot::Working { .. }
                | say::Slot::Result { .. }
                | say::Slot::Failed
        );
        let inner = match slot {
            say::Slot::Asking { connection } => {
                let (yes, no) = (connection.clone(), connection);
                let say = "A new Claude wants to use your editor. Allow?";
                view! {
                    <i class="mark"></i>
                    <div class="say" title=say>{say}</div>
                    <button class="b box" on:click=order(AssistantOrder::Allow { connection: yes })>"Allow"</button>
                    <button class="b" on:click=order(AssistantOrder::Remove { connection: no })>"No"</button>
                }
                .into_any()
            }
            say::Slot::NotConnected => view! {
                <i class="mark off"></i>
                <div class="say">"Claude: not connected"</div>
                <button class="b" on:click=move |_| local.open_window(Window::Connect)>"Connect"</button>
            }
            .into_any(),
            say::Slot::Idle => view! {
                <i class="mark off"></i>
                <div class="say">"Claude: connected"</div>
                <button class="b icon" title="Claude" aria-label="Claude" on:click=move |ev| local.open_menu(MenuKind::Claude, &ev)>
                    <Picture icon=Icon::Down/>
                </button>
            }
            .into_any(),
            say::Slot::Working { line } => {
                let tip = line.clone();
                view! {
                <i class="mark plain"></i><i class="spin"></i>
                <div class="say" title=tip>{line}</div>
                <button class="b box" title="End what Claude is doing now. Nothing it has not finished is kept." on:click=|_| stop_claude()>"Stop"</button>
            }
            .into_any()
            }
            ,
            say::Slot::Result { line } => {
                let tip = line.clone();
                view! {
                <i class="mark"></i>
                <div class="say" title=tip>{line}</div>
                <button class="b box" on:click=move |_| e.right_tab.set(Tab::Changes)>"Review"</button>
                <button class="b" on:click=|_| take_back(Request::UndoAllByClaude { even_mine: false })>"Undo all"</button>
            }
            .into_any()
            }
            ,
            say::Slot::Failed => view! {
                <i class="mark off"></i>
                <div class="say">"Claude's last step didn't work. Nothing changed."</div>
            }
            .into_any(),
            say::Slot::Paused => view! {
                <i class="mark off"></i>
                <div class="say">"Claude is paused"</div>
                <button class="b" on:click=order(AssistantOrder::Continue)>"Let Claude continue"</button>
            }
            .into_any(),
        };
        Some(view! { <div id="slot" class:wide=wide>{inner}</div> })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_and_export_have_their_keys() {
        assert_eq!(top_key(true, false, "z"), Some(TopKey::Undo));
        assert_eq!(top_key(true, true, "z"), Some(TopKey::Redo));
        assert_eq!(top_key(true, false, "y"), Some(TopKey::Redo));
        assert_eq!(top_key(true, false, "e"), Some(TopKey::Export));
        assert_eq!(top_key(false, false, "z"), None);
        assert_eq!(top_key(false, false, "e"), None);
    }
}
