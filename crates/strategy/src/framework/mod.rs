//! The strategy contract: the [`Strategy`] trait and the vocabulary it speaks in —
//! [`QuoteIntent`] (a desired quote, not an order), the reused [`IntentBuf`], and the
//! [`Urgency`] a quote carries.

mod intent_buf;
mod quote_intent;
mod strategy;
mod urgency;

pub use intent_buf::*;
pub use quote_intent::*;
pub use strategy::*;
pub use urgency::*;
