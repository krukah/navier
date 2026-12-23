//! Enforces the navier crate DAG: acyclic, rooted at `base`, venue-agnostic above `hyperliquid`.
//!
//! `cargo-deny` cannot check internal layering, so [`Dag`] parses each member manifest and asserts
//! every crate's internal dependencies are a subset of what its allow-table permits. Run via the
//! `dag` test.

mod dag;

#[cfg(test)]
mod tests;

pub use dag::*;
