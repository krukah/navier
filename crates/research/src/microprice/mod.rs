//! Port of `research/microprice.py` — validate the substrate's microprice adjustment against
//! realized forward mid drift (SIGNALS §2.3).
//!
//! The substrate anchors quotes on the microprice `= mid + g(I,S)`; today the weighted-mid
//! adjustment `g_wmid = (I−0.5)·S`, i.e. exactly `microprice − mid` in a recorded signal CSV.
//! The micro-price (Stoikov 2017) is `lim_{τ→∞} E[mid_{t+τ} − mid_t | state]`, so the question
//! is empirical: does realized forward drift `ΔM` converge to our adjustment `g_sub`, per
//! imbalance bin and horizon? `ΔM(long) ≈ g_sub`, monotonic in imbalance ⇒ well-calibrated;
//! `ΔM` below `g_sub` ⇒ weighted-mid overshoots and the data wants a fitted `g`-table.
//!
//! Namespaced (`research::microprice`) because its [`load`] would collide with the journal
//! [`load`](crate::load) at the crate root.

mod series;
mod sweep;

pub use series::*;
pub use sweep::*;
