//! `navier-strategy` — strategies and their composition.
//!
//! The `Strategy` trait, the deterministic Allocator/Portfolio, and the three families:
//! `mm` (AS/GLFT spread + inventory), `carry` (funding), `prediction` (OFI/flow/lead-
//! lag). Strategies are pure functions of `(FeatureSnapshot, inventory view, params)`
//! emitting `QuoteIntent`s — never orders. By construction they cannot reach the
//! venue/OMS/risk or each other (ADR-0002); composition happens once, in the Allocator.
//!
//! Phase-0 skeleton (ROADMAP: MM lands in Phase 3, CARRY/PREDICTION in Phase 5).
//! Depends ONLY on `navier-core` and `navier-signal`. See `docs/strategy/FRAMEWORK.md`.
