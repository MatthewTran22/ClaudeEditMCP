//! The heart of the editor: what a project is, and every way to change it.
//!
//! Nothing here touches a disk, a thread or a screen, so the engine and the page both use it,
//! and everything can be tested in a moment.

pub mod animation;
pub mod apply;
pub mod captions;
pub mod chat;
pub mod change;
pub mod check;
pub mod command;
pub mod creative;
pub mod layers;
pub mod layout;
pub mod library;
pub mod figure;
pub mod pauses;
pub mod pose;
pub mod project;
pub mod refused;
pub mod review;
pub mod split;
pub mod strip;
pub mod time;
pub mod words;

pub use animation::*;
pub use apply::{Made, apply};
pub use change::{Author, Change, Step};
pub use command::*;
pub use creative::*;
pub use layout::{Layout, Stretch, lay_out, lay_out_main};
pub use library::*;
pub use project::*;
pub use refused::{Refused, refused};
pub use strip::{PlacedRaw, Spot, Strip, strip};
pub use time::{Frames, Rate, Ticks};
