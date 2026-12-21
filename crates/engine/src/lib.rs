//! `engine` — the hybrid runtime. Owns the SPSC ring boundary and programs against `venue`
//! traits, never `hyperliquid`. [`Pipeline`] folds `book → signal → strategy → allocator → risk →
//! oms → plan`; [`Spinner`] drives it from ingress to egress; [`Engine`] is the book-only consumer
//! the live tape uses. The pinned spin thread and tokio wiring live in `app`.

mod engine;
mod pipeline;
mod ring;
mod spinner;

#[cfg(test)]
mod tests;

pub use engine::*;
pub use pipeline::*;
pub use ring::*;
pub use spinner::*;
