//! `tui` — the terminal cockpit for manual execution.
//!
//! A ratatui/crossterm console generic over the [`Venue`] seam: it reads account/mids/resting
//! snapshots on demand and submits one-shot manual orders. `app` injects the hyperliquid-backed
//! [`Venue`]; offline runs and tests use [`MockVenue`]. Nothing here names an exchange.

mod app;
mod error;
mod screens;
mod terminal;
mod traits;
mod venue;
mod widgets;

pub use error::TuiError;
pub use venue::{
    AccountSnapshot, MockVenue, OrderRequest, OrderTif, Position, RestingOrder, Venue,
};

use std::sync::Arc;

/// Run the cockpit against `venue` until the operator quits. Sets up and tears down the terminal
/// (including on panic) around the event loop.
pub async fn run(venue: Arc<dyn Venue>) -> Result<(), TuiError> {
    app::App::new(venue).run().await
}
