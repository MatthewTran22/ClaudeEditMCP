//! The top bar, the frame around the preview, the right panel (Details, Changes) and everything that
//! floats over the editor: menus, windows, questions.
//!
//! Not built, and not shown as dead buttons: Settings and Keyboard shortcuts (no keys to list yet),
//! handles, snapping lines, the aim point and typing in place on the picture, Add to edit in the source
//! view, "Play changes", the two pictures at a cut, Claude's "Close" after a failed step.

mod caption;
mod kit;
mod panel;
mod preview;
pub mod say;
mod sizes;
mod top;
mod windows;

pub use kit::Local;
pub use panel::RightPanel;
pub use preview::Preview;
pub use sizes::{Grip, Side, Sizes, restore};
pub use top::TopBar;
pub use windows::Overlays;
