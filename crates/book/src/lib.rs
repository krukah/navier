//! `book` — order-book reconstruction.
//!
//! Rebuilds the L2 book from snapshots, incremental level updates, and BBO, exposing
//! top-of-book, depth, best-level imbalance, and the closed-form weighted-mid with in-
//! place, allocation-free updates suitable for the hot path (CONVENTIONS §3). The
//! substrate `signal` builds on.
//!
//! Scope boundary: the book owns only *closed-form* structural values. The estimated
//! microprice `P_micro = M + g(I,S)` is a `signal` concern — `g` is research-
//! estimated and not closed-form (SIGNALS §2). The book exposes the analytic
//! `weighted_mid` (`P_wmid`, the best-level identity) as the baseline anchor.
//!
//! Depends only on `base`. See `docs/ARCHITECTURE.md`, `docs/SIGNALS.md`.

mod book;
mod ladder;

#[cfg(test)]
mod tests;

pub use book::Book;
