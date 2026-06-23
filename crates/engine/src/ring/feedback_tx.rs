//! Producer half of the feedback ring — held by the control plane (the action sender's reject
//! callback). Single producer. Thin wrapper over `rtrb`; nothing outside the ring modules names it.

use base::Cloid;
use rtrb::Producer;

/// The producer side of the feedback ring: rejected `Cloid`s flowing control plane → engine, so the
/// OMS can drop an order the venue refused (OMS §6).
pub struct FeedbackTx(Producer<Cloid>);

impl FeedbackTx {
    pub(crate) fn new(producer: Producer<Cloid>) -> Self {
        Self(producer)
    }

    /// Push one rejected `cloid`. On a full ring it is handed back — reconciliation is best-effort
    /// (a dropped reject self-heals on the next requote, never a panic). Non-blocking.
    pub fn push(&mut self, cloid: Cloid) -> Result<(), Cloid> {
        self.0.push(cloid).map_err(|rtrb::PushError::Full(c)| c)
    }
}
