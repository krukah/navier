//! Control-plane → engine feedback (RUNTIME §1): the payload of the feedback ring.

use base::{AssetId, Cloid, SignedQty};

/// One message the control plane loops back to the engine over the feedback ring, folded into the
/// decision pipeline before the next event batch:
///
/// - [`Reject`](Self::Reject) — the venue refused an order; drop the optimistically-believed rung so
///   the next fold re-places it (OMS §6).
/// - [`Assign`](Self::Assign) — the authoritative position for an instrument, from the
///   `clearinghouseState` poll; overwrites the engine's believed inventory so it never drifts from
///   the venue (seeds at startup, corrects across reconnects — `MM_SKEW_HANDOFF` Feature A).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineFeedback {
    /// The venue refused an order — drop the optimistically-believed rung so the next fold re-places it.
    Reject(Cloid),
    /// The authoritative position for an instrument (from the `clearinghouseState` poll) — overwrite
    /// the engine's believed inventory so it never drifts from the venue.
    Assign(AssetId, SignedQty),
}
