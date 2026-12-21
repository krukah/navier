//! The three clocks every recorded event carries: monotonic (intra-box
//! ordering), wall (cross-source alignment, replay across restarts), and the optional
//! venue-supplied time (feed-latency decomposition).

use base::{MonoInstant, WallMs};

/// Monotonic + wall + (optional) venue time, stamped at the normalization edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamps {
    mono: MonoInstant,
    wall: WallMs,
    venue: Option<WallMs>,
}

impl Stamps {
    /// Stamp an event. `venue` is `None` for events the venue did not timestamp (e.g.
    /// our own control-plane transitions).
    #[must_use]
    pub const fn new(mono: MonoInstant, wall: WallMs, venue: Option<WallMs>) -> Self {
        Self { mono, wall, venue }
    }

    /// Monotonic engine time — the intra-box ordering authority.
    #[must_use]
    pub const fn mono(self) -> MonoInstant {
        self.mono
    }

    /// Wall-clock time (Unix ms) captured at the edge.
    #[must_use]
    pub const fn wall(self) -> WallMs {
        self.wall
    }

    /// Venue-supplied time, when the event carried one.
    #[must_use]
    pub const fn venue(self) -> Option<WallMs> {
        self.venue
    }
}
