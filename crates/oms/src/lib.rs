//! `oms` — order management: diffs the risk-approved target book into a minimal `OrderPlan` in the
//! hot loop and reconciles believed vs venue state from fills and rejections.
//!
//! Believed resting orders ([`RestingOrder`]) are keyed by `Cloid` and updated optimistically; the
//! `OrderState` machine, rate-budget shedding and reconnect recovery come later.

mod oms;
mod resting_order;

#[cfg(test)]
mod tests;

pub use oms::*;
pub use resting_order::*;
