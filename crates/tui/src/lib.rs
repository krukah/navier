//! `tui` — the terminal cockpit for manual execution.
//!
//! A ratatui/crossterm console generic over the [`Venue`] seam: it reads account/mids/resting
//! snapshots on demand and submits one-shot manual orders. `app` injects the hyperliquid-backed
//! [`Venue`] and runs it with [`App`]; offline runs and tests use [`MockVenue`].

mod app;
mod error;
mod screens;
mod step;
mod terminal;
mod traits;
mod venue;
mod widgets;

pub use app::App;
pub use error::TuiError;
pub use venue::{AccountSnapshot, MockVenue, OrderRequest, OrderTif, Position, RestingOrder, Venue};
