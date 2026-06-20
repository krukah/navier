//! A per-agent nonce cursor (HYPERLIQUID §4.4).

use base::WallMs;

/// A per-signer nonce cursor enforcing HL's strictly-increasing-ms rule (HYPERLIQUID §4.4). The
/// venue requires each agent's nonce to be strictly greater than the smallest of its 100
/// most-recent nonces and within `(T − 2 days, T + 1 day)`; a fast MM can exhaust that 100-wide
/// window on one agent, which is what motivates the multi-agent fan-out (§4.3).
///
/// The wall-clock ms is read at the control-plane edge and passed in — this type only guarantees
/// strict monotonicity, bumping by one when issued more than once inside the same millisecond, and
/// never regressing if the wall clock skews backwards. One cursor lives per agent on the action
/// sender; it is single-owner mutable state, never shared across threads.
pub struct Nonce {
    last: u64,
}

impl Nonce {
    /// A fresh cursor — no nonce issued yet.
    pub fn new() -> Self {
        Self { last: 0 }
    }

    /// The next strictly-increasing nonce for the current wall clock: `max(now_ms, last + 1)`.
    /// Tracks wall time when it advances, bumps by one on a within-ms collision or backward skew.
    pub fn next(&mut self, now: WallMs) -> u64 {
        let next = now.millis().max(self.last + 1);
        self.last = next;
        next
    }

    /// The most recently issued nonce (`0` before the first).
    pub fn last(&self) -> u64 {
        self.last
    }
}

impl Default for Nonce {
    fn default() -> Self {
        Self::new()
    }
}
