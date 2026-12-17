//! The icon by the clock. The app goes on working for Claude with its window closed, and this is how a
//! person sees that it runs, opens the window again, or stops it.

use std::sync::Arc;
use std::time::Duration;

use editor_core::{Refused, refused};
use editor_engine::Engine;
use editor_messages::{AssistantOrder, AssistantState, AssistantStatus};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use tauri::AppHandle;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

use crate::window::bring_to_front;

/// What the status line says about Claude.
pub fn describe(status: Option<&AssistantStatus>) -> String {
    // A waiting Claude is the one thing that needs the person, so it comes before anything else.
    if status.is_some_and(|s| s.connections.iter().any(|c| !c.allowed)) {
        return "Claude: waiting for you to say Allow".into();
    }
    match status.map(|s| &s.state) {
        None => "Claude is not built in".into(),
        Some(AssistantState::NotConnected) => "Claude: waiting for a connection".into(),
        Some(AssistantState::Connected) => "Claude: connected".into(),
        Some(AssistantState::Working { doing }) => format!("Claude: {doing}"),
        Some(AssistantState::Paused) => "Claude: paused".into(),
        Some(AssistantState::Failed) => "Claude: the last script did not work".into(),
    }
}

/// Ask a yes or no question in a window of its own.
pub fn confirm(title: &str, text: &str) -> bool {
    let answer = MessageDialog::new()
        .set_level(MessageLevel::Warning)
        .set_title(title)
        .set_description(text)
        .set_buttons(MessageButtons::YesNo)
        .show();
    answer == MessageDialogResult::Yes
}

/// Ends the program, after asking when an export would be lost.
pub fn quit(app: &AppHandle, engine: &Engine) {
    if engine.export_running()
        && !confirm(
            "Quit the editor?",
            "A video is still being exported. If you quit now, it will be lost.",
        )
    {
        return;
    }
    engine.log("window", "info", "quit from the tray");
    app.exit(0);
}

pub fn install(app: &AppHandle, engine: &Arc<Engine>) -> Result<(), Refused> {
    let cannot =
        |e: tauri::Error| refused("cannot_start", format!("The tray icon can't start: {e}"));
    let open =
        MenuItem::with_id(app, "open", "Open the editor", true, None::<&str>).map_err(cannot)?;
    let status =
        MenuItem::with_id(app, "status", describe(None), false, None::<&str>).map_err(cannot)?;
    let stop_claude = MenuItem::with_id(app, "stop_claude", "Stop Claude", false, None::<&str>)
        .map_err(cannot)?;
    let line = PredefinedMenuItem::separator(app).map_err(cannot)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>).map_err(cannot)?;
    let menu = Menu::with_items(app, &[&open, &status, &stop_claude, &line, &quit_item])
        .map_err(cannot)?;
    let icon = app
        .default_window_icon()
        .cloned()
        .ok_or_else(|| refused("cannot_start", "The program has no icon."))?;
    let for_menu = engine.clone();
    let tray = TrayIconBuilder::with_id("editor")
        .icon(icon)
        .tooltip("Editor is running")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "open" => bring_to_front(app),
            "stop_claude" => for_menu.order_assistant(AssistantOrder::Stop),
            "quit" => quit(app, &for_menu),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            let opens = matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } | TrayIconEvent::DoubleClick { .. }
            );
            if opens {
                bring_to_front(tray.app_handle());
            }
        })
        .build(app)
        .map_err(cannot)?;

    // Says what Claude does, in the menu and in the tip over the icon.
    let engine = engine.clone();
    let looking = std::thread::Builder::new()
        .name("tray".into())
        .spawn(move || {
            let mut shown = String::new();
            loop {
                let status_now = engine.assistant_status();
                // Stop is only offered while there is something to stop.
                let working = status_now
                    .as_ref()
                    .is_some_and(|s| matches!(s.state, AssistantState::Working { .. }));
                let _ = stop_claude.set_enabled(working);
                let now = describe(status_now.as_ref());
                if now != shown {
                    let _ = status.set_text(&now);
                    // Windows cuts a tip at 127 characters.
                    let _ = tray.set_tooltip(Some(
                        format!("Editor is running. {now}")
                            .chars()
                            .take(120)
                            .collect::<String>(),
                    ));
                    shown = now;
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        });
    looking
        .map(|_| ())
        .map_err(|e| refused("cannot_start", format!("The tray can't start: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_messages::Connection;

    fn status(allowed: bool) -> AssistantStatus {
        let connection = Connection {
            id: "c".into(),
            name: "Claude".into(),
            since: 0,
            allowed,
        };
        AssistantStatus {
            state: AssistantState::Connected,
            address: String::new(),
            changes: 0,
            result: None,
            connections: vec![connection],
        }
    }

    #[test]
    fn the_tray_says_when_a_claude_waits_for_allow() {
        assert_eq!(
            describe(Some(&status(false))),
            "Claude: waiting for you to say Allow"
        );
        assert_eq!(describe(Some(&status(true))), "Claude: connected");
    }
}
