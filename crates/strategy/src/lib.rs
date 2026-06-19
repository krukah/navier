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
//! `base::TargetBook` per instrument (the shared strategy→risk→oms contract). The blend + lean, the
//! same-level priority policy, and the mm/carry/prediction families land next (open canon
//! decisions for the first two). One type per module (CONVENTIONS §10), re-exported here.
//! Depends ONLY on `base` and `signal`. See `docs/strategy/FRAMEWORK.md`, `ALLOCATOR.md`.

mod allocator;
mod budget;
mod conflict_policy;
mod intent_buf;
mod inventory;
mod inventory_view;
mod microprice_maker;
mod mm_params;
mod portfolio;
mod quote_intent;
mod strategy;
mod sum_merge;
mod urgency;

pub use allocator::Allocator;
pub use budget::Budget;
pub use conflict_policy::ConflictPolicy;
pub use intent_buf::IntentBuf;
pub use inventory::Inventory;
pub use inventory_view::InventoryView;
pub use microprice_maker::MicropriceMaker;
pub use mm_params::MmParams;
pub use portfolio::Portfolio;
pub use quote_intent::QuoteIntent;
pub use strategy::Strategy;
pub use sum_merge::SumMerge;
pub use urgency::Urgency;
