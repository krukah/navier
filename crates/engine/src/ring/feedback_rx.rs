//! Consumer half of the feedback ring — drained by the engine spin loop alongside ingress. Single
//! consumer. Thin wrapper over `rtrb`; nothing outside the ring modules names it.

use base::Cloid;
use rtrb::Consumer;

/// The consumer side of the feedback ring: rejected `Cloid`s the spinner folds into the OMS.
pub struct FeedbackRx(Consumer<Cloid>);

impl FeedbackRx {
    pub(crate) fn new(consumer: Consumer<Cloid>) -> Self {
        Self(consumer)
    }
}

impl Iterator for FeedbackRx {
    type Item = Cloid;

    /// Pop the next rejected cloid, or `None` if the ring is empty. Non-blocking.
    fn next(&mut self) -> Option<Self::Item> {
        self.0.pop().ok()
    }
}
