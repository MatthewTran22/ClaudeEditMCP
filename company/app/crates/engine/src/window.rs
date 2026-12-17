//! What only a real window can do. The desktop crate does it; a browser can not.

use std::path::{Path, PathBuf};

use editor_core::{Refused, refused};

pub trait Window: Send + Sync {
    /// This is a real window (not a browser, not a test). The page then leaves files and the clipboard to it.
    fn is_real(&self) -> bool {
        false
    }
    /// The app also works with its window closed, from the tray.
    fn is_open(&self) -> bool;
    /// Open the window, or bring it to the front.
    fn show(&self);
    /// The Windows file window. None when the person closes it.
    fn pick_files(&self) -> Result<Option<Vec<PathBuf>>, Refused>;
    fn pick_file(&self, title: &str) -> Result<Option<PathBuf>, Refused>;
    fn pick_folder(&self) -> Result<Option<PathBuf>, Refused>;
    fn show_in_folder(&self, path: &Path) -> Result<(), Refused>;
    fn open_file(&self, path: &Path) -> Result<(), Refused>;
    /// What was copied last, in any program.
    fn clipboard(&self) -> Result<Clipboard, Refused>;
    /// Our own clips were copied: put a mark on the Windows clipboard.
    fn mark_clipboard(&self);
}

pub enum Clipboard {
    /// Our mark is still there, so what was copied in the editor is the newest.
    Ours,
    Files(Vec<PathBuf>),
    /// A picture, as a PNG file.
    Picture(Vec<u8>),
    Empty,
}

/// For the development server and tests.
pub struct NoWindow;

fn no_window<T>() -> Result<T, Refused> {
    Err(refused(
        "no_window",
        "This only works in the app, not in a browser.",
    ))
}

impl Window for NoWindow {
    fn is_open(&self) -> bool {
        false
    }
    fn show(&self) {}
    fn pick_files(&self) -> Result<Option<Vec<PathBuf>>, Refused> {
        no_window()
    }
    fn pick_file(&self, _title: &str) -> Result<Option<PathBuf>, Refused> {
        no_window()
    }
    fn pick_folder(&self) -> Result<Option<PathBuf>, Refused> {
        no_window()
    }
    fn show_in_folder(&self, _path: &Path) -> Result<(), Refused> {
        no_window()
    }
    fn open_file(&self, _path: &Path) -> Result<(), Refused> {
        no_window()
    }
    fn clipboard(&self) -> Result<Clipboard, Refused> {
        Ok(Clipboard::Ours)
    }
    fn mark_clipboard(&self) {}
}
