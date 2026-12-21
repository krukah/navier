//! Producer half of the feedback ring — held by the control plane (the action sender's reject
//! callback and the inventory poll). Single producer. Thin wrapper over `rtrb`; nothing outside the
//! ring modules names it.

use rtrb::Producer;
use venue::EngineFeedback;

/// The producer side of the feedback ring: [`EngineFeedback`] flowing control plane → engine, so
/// the spinner folds venue rejections (OMS §6) and authoritative inventory (`MM_SKEW_HANDOFF`
/// Feature A) into the pipeline.
pub struct FeedbackTx(Producer<EngineFeedback>);

impl FeedbackTx {
    pub(crate) fn new(producer: Producer<EngineFeedback>) -> Self {
        Self(producer)
    }

    /// Push one feedback message. On a full ring it is handed back — reconciliation is best-effort
    /// (a dropped reject self-heals on the next requote, a dropped inventory set on the next poll,
    /// never a panic). Non-blocking.
    pub fn push(&mut self, feedback: EngineFeedback) -> Result<(), EngineFeedback> {
        self.0.push(feedback).map_err(|rtrb::PushError::Full(f)| f)
    }
}
