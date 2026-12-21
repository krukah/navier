//! `venue` — the venue abstraction: pure traits and normalized DTOs in `base` vocabulary.
//!
//! The engine and the simulator program against these traits, never a concrete exchange;
//! `hyperliquid` and `sim` implement them and only `app` selects which. The shapes are a sketch,
//! refined as the read/write paths land.

mod dto;
mod error;
mod traits;

pub use dto::*;
pub use error::*;
pub use traits::*;
