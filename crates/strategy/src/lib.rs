//! `strategy` — strategies and their composition.
//!
//! The `Strategy` trait, the deterministic Allocator/Portfolio, and the three families:
//! `mm` (AS/GLFT spread + inventory), `carry` (funding), `prediction` (OFI/flow/lead-
//! lag). Strategies are pure functions of `(FeatureSnapshot, inventory view, params)`
//! emitting `QuoteIntent`s — never orders. By construction they cannot reach the
//! venue/OMS/risk or each other (ADR-0002); composition happens once, in the Allocator.
//!
//! Phase-3: the framework contract — the [`Strategy`] trait and the types it speaks in:
//! [`QuoteIntent`] (a desired quote, not an order), the reused [`IntentBuf`], [`Urgency`], and
//! the read-only [`InventoryView`] over per-instrument [`Inventory`]. The Allocator and the
//! mm/carry/prediction families land next. One type per module (CONVENTIONS §10), re-exported
//! here. Depends ONLY on `base` and `signal`. See `docs/strategy/FRAMEWORK.md`.

mod intent_buf;
mod inventory;
mod inventory_view;
mod quote_intent;
mod strategy;
mod urgency;

pub use intent_buf::IntentBuf;
pub use inventory::Inventory;
pub use inventory_view::InventoryView;
pub use quote_intent::QuoteIntent;
pub use strategy::Strategy;
pub use urgency::Urgency;
