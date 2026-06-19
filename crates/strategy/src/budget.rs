//! The per-instrument sizing budget the Allocator clamps under (ALLOCATOR §3.3).

use base::*;

/// The per-instrument share of the shared budget the Allocator sizes the composed ladder
/// under (ALLOCATOR §3.3, §6): a cap on resting levels per side (conserving the open-order
/// cap) and a cap on resting notional per side (the capital/leverage allocation). Values are
/// injected config, never baked in; the **hard** position/notional/leverage caps live in
/// `risk`, which runs after composition — this is the softer sizing-under-allocation step.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    max_levels: usize,
    max_notional: Notional,
}

impl Budget {
    /// A budget admitting at most `max_levels` levels per side and `max_notional` resting
    /// notional per side.
    pub fn new(max_levels: usize, max_notional: Notional) -> Self {
        Self {
            max_levels,
            max_notional,
        }
    }

    /// The maximum number of resting levels per side.
    pub fn max_levels(&self) -> usize {
        self.max_levels
    }

    /// The maximum resting notional per side.
    pub fn max_notional(&self) -> Notional {
        self.max_notional
    }
}
