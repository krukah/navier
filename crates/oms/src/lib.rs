//! `oms` — order management and reconciliation.
//!
//! Tracks believed resting orders by `Cloid`/`Oid`, diffs the risk-approved target book
//! into a minimal `OrderPlan` (place/cancel/batchModify/cancelByCloid), enforces
//! throttling and the rate-limit/nonce budget, and reconciles believed vs venue state
//! from `orderUpdates`/`userFills` and on reconnect. Diffing runs in the hot loop;
//! reconciliation runs on the control plane and loops corrections back through ingress.
//!
//! Phase-3: the diff core. [`Oms::diff`] turns a risk-approved `base::TargetBook` into the
//! minimal [`OrderPlan`](venue::OrderPlan) — cancel vanished levels, place new rungs,
//! `batchModify` levels drifted outside the no-churn tolerance band, leave in-band levels
//! untouched (OMS §4). Believed resting orders ([`RestingOrder`]) are keyed by `Cloid` and
//! updated optimistically; the `OrderState` machine, rate-budget shedding, and reconciliation
//! (OMS §2, §5, §6) land next. One type per module (CONVENTIONS §10), re-exported here.
//! Depends on `base` and `venue`. See `docs/OMS.md`.

mod oms;
mod resting_order;

#[cfg(test)]
mod tests;

pub use oms::Oms;
pub use resting_order::RestingOrder;
