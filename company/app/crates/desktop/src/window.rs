//! The real `Window`: file windows, Explorer, the clipboard, and showing or hiding the window.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use editor_core::{Refused, refused};
use editor_engine::{Clipboard, Window};
use tauri::{AppHandle, Manager};

use crate::clipboard;

/// The name of the one window.
pub const MAIN: &str = "main";

const WANTED: &[&str] = &[
    "mp4", "mov", "mkv", "webm", "png", "jpg", "jpeg", "webp", "gif", "mp3", "wav", "m4a",
];

/// Made before the program exists, because the engine wants it first; the program is given to it later.
#[derive(Clone, Default)]
pub struct DesktopWindow {
    app: Arc<OnceLock<AppHandle>>,
}

impl DesktopWindow {
    pub fn attach(&self, app: AppHandle) {
        let _ = self.app.set(app);
    }
}

/// Open the window, or bring it to the front. Also used by the second copy of the program.
pub fn bring_to_front(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN) else {
        return;
    };
    // Each of these can fail when the window is already in that state, which is fine.
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

impl Window for DesktopWindow {
    fn is_real(&self) -> bool {
        true
    }

    fn is_open(&self) -> bool {
        let window = self.app.get().and_then(|app| app.get_webview_window(MAIN));
        window
            .is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
    }

    fn show(&self) {
        if let Some(app) = self.app.get() {
            bring_to_front(app);
        }
    }

    fn pick_files(&self) -> Result<Option<Vec<PathBuf>>, Refused> {
        let dialog = rfd::FileDialog::new()
            .set_title("Add files")
            .add_filter("Videos, pictures and sound", WANTED)
            .add_filter("All files", &["*"]);
        Ok(dialog.pick_files())
    }

    fn pick_file(&self, title: &str) -> Result<Option<PathBuf>, Refused> {
        Ok(rfd::FileDialog::new().set_title(title).pick_file())
    }

    fn pick_folder(&self) -> Result<Option<PathBuf>, Refused> {
        Ok(rfd::FileDialog::new()
            .set_title("Choose a folder")
            .pick_folder())
    }

    fn show_in_folder(&self, path: &Path) -> Result<(), Refused> {
        if !path.exists() {
            return Err(refused(
                "not_found",
                format!("{} is not there any more.", path.display()),
            ));
        }
        // Explorer wants backslashes, and reports failure even when it worked, so its answer is ignored.
        let windows_path = path.to_string_lossy().replace('/', "\\");
        std::process::Command::new("explorer")
            .arg(format!("/select,{windows_path}"))
            .spawn()
            .map_err(|e| refused("cannot_open", format!("Can't open Explorer: {e}")))?;
        Ok(())
    }

    fn open_file(&self, path: &Path) -> Result<(), Refused> {
        if !path.exists() {
            return Err(refused(
                "not_found",
                format!("{} is not there any more.", path.display()),
            ));
        }
        open::that_detached(path)
            .map_err(|e| refused("cannot_open", format!("Can't open {}: {e}", path.display())))
    }

    fn clipboard(&self) -> Result<Clipboard, Refused> {
        clipboard::read()
    }

    fn mark_clipboard(&self) {
        // The person's copy still works inside the editor if the mark can not be written.
        let _ = clipboard::mark();
    }
}
