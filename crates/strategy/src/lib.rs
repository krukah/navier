//! `strategy` — strategies and their composition.
//!
//! The `Strategy` trait, the deterministic Allocator/Portfolio, and the three families:
//! `mm` (AS/GLFT spread + inventory), `carry` (funding), `prediction` (OFI/flow/lead-
//! lag). Strategies are pure functions of `(FeatureSnapshot, inventory view, params)`
//! emitting `QuoteIntent`s — never orders. By construction they cannot reach the
//! venue/OMS/risk or each other (ADR-0002); composition happens once, in the Allocator.
//!
//! Phase-3: the framework contract and the composition operator. The [`Strategy`] trait and
//! the types it speaks in — [`QuoteIntent`] (a desired quote, not an order), the reused
//! [`IntentBuf`], [`Urgency`], the read-only [`InventoryView`] over per-instrument
//! [`Inventory`] — plus the [`Allocator`]: the deterministic fold that merges same-side,
//! nets opposing (the self-trade defense), and sizes under a [`Budget`] into one
//! [`TargetBook`]/[`TargetLevel`] per instrument. The inventory blend + drift lean, the
//! same-level priority policy, and the mm/carry/prediction families land next (open canon
//! decisions for the first two). One type per module (CONVENTIONS §10), re-exported here.
//! Depends ONLY on `base` and `signal`. See `docs/strategy/FRAMEWORK.md`, `ALLOCATOR.md`.

mod allocator;
mod budget;
mod intent_buf;
mod inventory;
mod inventory_view;
mod quote_intent;
mod strategy;
mod target_book;
mod target_level;
mod urgency;

pub use allocator::Allocator;
pub use budget::Budget;
pub use intent_buf::IntentBuf;
pub use inventory::Inventory;
pub use inventory_view::InventoryView;
pub use quote_intent::QuoteIntent;
pub use strategy::Strategy;
pub use target_book::TargetBook;
pub use target_level::TargetLevel;
pub use urgency::Urgency;
