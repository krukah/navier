//! The reused per-tick buffer strategies append into (FRAMEWORK §3.1).

use crate::framework::QuoteIntent;

/// The scratch buffer every enabled strategy appends its [`QuoteIntent`]s into each tick. One
/// buffer is reused across ticks: [`clear`](IntentBuf::clear) drops the contents but **retains
/// the capacity**, so steady-state quoting is allocation-free in the spin loop (FRAMEWORK §1,
/// rule 2). The Allocator reads the filled buffer to compose the target book.
#[derive(Clone, Debug, Default)]
pub struct IntentBuf {
    intents: Vec<QuoteIntent>,
}

impl IntentBuf {
    /// An empty buffer.
    pub fn new() -> Self {
        Self::default()
    }

    /// A buffer pre-sized for `capacity` intents, so the spin loop never grows it.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            intents: Vec::with_capacity(capacity),
        }
    }

    /// Append one intent.
    pub fn push(&mut self, intent: QuoteIntent) {
        self.intents.push(intent);
    }

    /// Drop all intents but keep the backing capacity — called once per tick before the
    /// strategies run.
    pub fn clear(&mut self) {
        self.intents.clear();
    }

    /// The intents appended this tick.
    pub fn as_slice(&self) -> &[QuoteIntent] {
        &self.intents
    }

    /// Iterate the appended intents.
    pub fn iter(&self) -> impl Iterator<Item = &QuoteIntent> {
        self.intents.iter()
    }

    /// How many intents are buffered.
    pub fn len(&self) -> usize {
        self.intents.len()
    }

    /// Whether no intents are buffered.
    pub fn is_empty(&self) -> bool {
        self.intents.is_empty()
    }
}
