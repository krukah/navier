//! The three clocks every recorded event carries (RESEARCH §1.2): monotonic (intra-box
//! ordering), wall (cross-source alignment, replay across restarts), and the optional
//! venue-supplied time (feed-latency decomposition).

use navier_core::{MonoInstant, WallMs};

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
    pub const fn new(mono: MonoInstant, wall: WallMs, venue: Option<WallMs>) -> Self {
        Self { mono, wall, venue }
    }

    /// Monotonic engine time — the intra-box ordering authority.
    pub const fn mono(self) -> MonoInstant {
        self.mono
    }

    /// Wall-clock time (Unix ms) captured at the edge.
    pub const fn wall(self) -> WallMs {
        self.wall
    }

    /// Venue-supplied time, when the event carried one.
    pub const fn venue(self) -> Option<WallMs> {
        self.venue
    }
}
