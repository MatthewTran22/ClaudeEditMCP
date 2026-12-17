//! Everything the page and the engine say to each other.
//!
//! The page sends a `Request` to `POST /api` and gets `Result<Reply, Refused>` back, as JSON. The engine
//! sends an `Event` over the web socket at `/events` whenever something changed, whoever changed it.
//! Pictures, sound and video have their own addresses: see `address`.

pub mod address;
mod event;
mod request;
mod state;

/// Here too, because export orders and previews use it.
pub use editor_core::Stretch;
pub use event::Event;
pub use request::*;
pub use state::*;
