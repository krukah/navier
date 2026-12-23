//! Validate the substrate's microprice adjustment against realized forward mid drift (SIGNALS
//! §2.3), ported from `microprice.py`. The substrate anchors on `mid + g(I,S)`, today the
//! weighted-mid `g_sub = (I−0.5)·S`. Stoikov's micro-price is the limit of `E[ΔM | state]`, so
//! the check is empirical: `ΔM(long) ≈ g_sub` and monotonic in imbalance ⇒ well-calibrated;
//! `ΔM` below `g_sub` ⇒ weighted-mid overshoots and the data wants a fitted `g`-table.

mod series;
mod sweep;

#[cfg(test)]
mod tests;

pub use series::*;
pub use sweep::*;
