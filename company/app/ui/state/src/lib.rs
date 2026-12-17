//! What the page knows, and how it talks to the engine. Every part of the interface gets the same
//! `Editor` with `editor()`, reads its signals, and changes the project only through `edit`.

mod connection;
mod editor;
mod files;

pub use connection::ask;
pub use editor::{Editor, Marks, Selection, SourceView, Tab, View, editor, recall, start};
pub use files::{DropSpot, add_files, upload};
