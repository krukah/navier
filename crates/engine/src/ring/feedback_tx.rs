//! Producer half of the feedback ring — held by the control plane (the action sender's reject
//! callback and the inventory poll). Single producer. Thin wrapper over `rtrb`; nothing outside the
//! ring modules names it.

use rtrb::{Producer, RingBuffer};
use venue::EngineFeedback;

use crate::ring::FeedbackRx;

/// The producer side of the feedback ring: [`EngineFeedback`] flowing control plane → engine, so
/// the spinner folds venue rejections and authoritative inventory into
/// the pipeline.
pub struct FeedbackTx(Producer<EngineFeedback>);

impl FeedbackTx {
    /// Allocate a ring with room for `capacity` feedback messages once at startup, returning both halves.
    #[must_use]
    pub fn ring(capacity: usize) -> (Self, FeedbackRx) {
        let (producer, consumer) = RingBuffer::new(capacity);
        (Self(producer), FeedbackRx::new(consumer))
    }

    /// Push one feedback message. On a full ring it is handed back — reconciliation is best-effort
    /// (a dropped reject self-heals on the next requote, a dropped inventory set on the next poll,
    /// never a panic). Non-blocking.
    pub fn push(&mut self, feedback: EngineFeedback) -> Result<(), EngineFeedback> {
        self.0.push(feedback).map_err(|rtrb::PushError::Full(f)| f)
    }
}
