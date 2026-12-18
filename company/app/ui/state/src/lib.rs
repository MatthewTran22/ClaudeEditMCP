//! What the page knows, and how it talks to the engine. Every part of the interface gets the same
//! `Editor` with `editor()`, reads its signals, and changes the project only through `edit`.

mod connection;
mod editor;
pub mod edits;
mod files;
pub mod placing;

pub use connection::ask;
pub use editor::{
    Carried, Dialog, Editor, LeftTab, Marks, RawAt, Selection, SourceView, Tab, View, Whole, editor,
    recall, start,
};
pub use files::{DropSpot, add_files, upload};
