//! The per-instrument sizing budget the Allocator clamps under.

use base::*;

/// The per-instrument share of the budget the Allocator sizes the composed ladder under: caps on
/// resting levels and resting notional per side. The **hard** position/notional/leverage caps
/// live in `risk`, after composition; this is the softer sizing-under-allocation step.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    max_levels: usize,
    max_notional: Notional,
}

impl Budget {
    /// A budget admitting at most `max_levels` levels per side and `max_notional` resting
    /// notional per side.
    #[must_use]
    pub fn new(max_levels: usize, max_notional: Notional) -> Self {
        Self {
            max_levels,
            max_notional,
        }
    }

    /// The maximum number of resting levels per side.
    #[must_use]
    pub fn max_levels(&self) -> usize {
        self.max_levels
    }

    /// The maximum resting notional per side.
    #[must_use]
    pub fn max_notional(&self) -> Notional {
        self.max_notional
    }

    /// Size one best-first side: keep levels while the level cap and the running notional cap
    /// allow, skipping any level below the min notional.
    #[must_use]
    pub fn fit(&self, levels: Vec<TargetLevel>) -> Vec<TargetLevel> {
        let mut kept = Vec::new();
        let mut notional = 0i128;
        for level in levels {
            if kept.len() == self.max_levels() {
                break;
            }
            let n = level.notional();
            if n < MIN_NOTIONAL_USD {
                continue;
            }
            if notional + n.mantissa() > self.max_notional().mantissa() {
                break;
            }
            notional += n.mantissa();
            kept.push(level);
        }
        kept
    }
}
