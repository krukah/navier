//! `navier-book` — order-book reconstruction.
//!
//! Rebuilds the L2 book from `isSnapshot` + diffs and BBO, exposing depth, microprice,
//! imbalance, and top-of-book accessors with in-place, allocation-free updates suitable
//! for the hot path (CONVENTIONS §3). The substrate `navier-signal` builds on.
//!
//! Phase-0 skeleton (ROADMAP Phase 1 lands the implementation). Depends only on
//! `navier-core`. See `docs/ARCHITECTURE.md`.
