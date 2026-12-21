//! The reused per-tick buffer strategies append into.

use crate::framework::QuoteIntent;

/// The scratch buffer strategies append their [`QuoteIntent`]s into each tick. Reused across
/// ticks: [`clear`](IntentBuf::clear) **retains the capacity**, so steady-state quoting is
/// allocation-free in the spin loop.
#[derive(Clone, Debug, Default)]
pub struct IntentBuf {
    intents: Vec<QuoteIntent>,
}

impl IntentBuf {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A buffer pre-sized for `capacity` intents, so the spin loop never grows it.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            intents: Vec::with_capacity(capacity),
        }
    }

    pub fn push(&mut self, intent: QuoteIntent) {
        self.intents_mut().push(intent);
    }

    /// Drop all intents but keep the backing capacity — called once per tick before the
    /// strategies run.
    pub fn clear(&mut self) {
        self.intents_mut().clear();
    }

    #[must_use]
    pub fn as_slice(&self) -> &[QuoteIntent] {
        &self.intents
    }

    pub fn iter(&self) -> impl Iterator<Item = &QuoteIntent> {
        self.intents.iter()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.intents.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.intents.is_empty()
    }

    fn intents_mut(&mut self) -> &mut Vec<QuoteIntent> {
        &mut self.intents
    }
}
