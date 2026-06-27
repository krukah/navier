//! Consumer half of the feedback ring — drained by the engine spin loop alongside ingress. Single
//! consumer. Thin wrapper over `rtrb`; nothing outside the ring modules names it.

use rtrb::Consumer;
use venue::EngineFeedback;

/// The consumer side of the feedback ring: [`EngineFeedback`] the spinner folds into the pipeline.
pub struct FeedbackRx(Consumer<EngineFeedback>);

impl FeedbackRx {
    pub(crate) fn new(consumer: Consumer<EngineFeedback>) -> Self {
        Self(consumer)
    }
}

impl Iterator for FeedbackRx {
    type Item = EngineFeedback;

    /// Pop the next feedback message, or `None` if the ring is empty. Non-blocking.
    fn next(&mut self) -> Option<Self::Item> {
        self.0.pop().ok()
    }
}
