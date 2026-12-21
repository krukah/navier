//! A per-agent nonce cursor (HYPERLIQUID §4.4).

use base::WallMs;

/// A per-agent nonce cursor for HL's rule (HYPERLIQUID §4.4): each nonce must beat the smallest of
/// the agent's last 100 and sit within `(T − 2d, T + 1d)`. Wall ms is passed in; this only
/// guarantees strict monotonicity, bumping by one within a millisecond or under backward skew.
/// Single-owner state, one per agent.
pub struct Nonce {
    last: u64,
}

impl Nonce {
    /// A fresh cursor — no nonce issued yet.
    #[must_use]
    pub fn new() -> Self {
        Self { last: 0 }
    }

    /// The next strictly-increasing nonce for the current wall clock: `max(now_ms, last + 1)`.
    /// Tracks wall time when it advances, bumps by one on a within-ms collision or backward skew.
    pub fn next(&mut self, now: WallMs) -> u64 {
        let next = now.millis().max(self.last() + 1);
        *self.last_mut() = next;
        next
    }

    /// The most recently issued nonce (`0` before the first).
    #[must_use]
    pub fn last(&self) -> u64 {
        self.last
    }

    fn last_mut(&mut self) -> &mut u64 {
        &mut self.last
    }
}

impl Default for Nonce {
    fn default() -> Self {
        Self::new()
    }
}
