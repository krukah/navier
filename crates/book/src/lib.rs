//! `book` — order-book reconstruction: rebuilds the L2 book from snapshots, level updates and BBO
//! in place, allocation-free, for the hot path. The substrate `signal` builds on.
//!
//! The book owns only closed-form values such as `weighted_mid`; the estimated microprice
//! `P_micro = M + g(I,S)` belongs to `signal`, since `g` is research-estimated.

mod book;
mod ladder;

#[cfg(test)]
mod tests;

pub use book::*;
