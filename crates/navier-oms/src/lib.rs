//! `navier-oms` — order management and reconciliation.
//!
//! Tracks believed resting orders by `Cloid`/`Oid`, diffs the risk-approved target book
//! into a minimal `OrderPlan` (place/cancel/batchModify/cancelByCloid), enforces
//! throttling and the rate-limit/nonce budget, and reconciles believed vs venue state
//! from `orderUpdates`/`userFills` and on reconnect. Diffing runs in the hot loop;
//! reconciliation runs on the control plane and loops corrections back through ingress.
//!
//! Phase-0 skeleton (ROADMAP Phase 3 lands the implementation). Depends on
//! `navier-core` and `navier-venue`. See `docs/OMS.md`.
