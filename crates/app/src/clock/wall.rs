//! Wall-clock edge source (Unix ms), used only at the edge per CONVENTIONS §3.

use std::time::{SystemTime, UNIX_EPOCH};

use base::{WallClock, WallMs};

#[derive(Clone, Copy)]
pub(crate) struct SystemWall;

impl WallClock for SystemWall {
    fn now_unix_ms(&self) -> WallMs {
        WallMs::new(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64),
        )
    }
}
