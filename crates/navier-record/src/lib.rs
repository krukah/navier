//! `navier-record` — the recorder and on-disk format.
//!
//! Captures L2 snapshots+diffs, BBO, trades, funding/asset-ctx, and our order/fill
//! events with monotonic + wall + venue timestamps, in a versioned, self-describing
//! format readable by Python/Polars. The format is the research contract (ADR-0003).
//! Recording drains *off* the hot path so it never perturbs the engine (CONVENTIONS §5).
//!
//! Phase-0 skeleton (ROADMAP Phase 1 lands the implementation). Depends on
//! `navier-core` and `navier-venue`. See `docs/RESEARCH.md`.
