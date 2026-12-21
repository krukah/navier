use base::{Exec, Level, MonoInstant, Pxx, Qty, WallMs};

use crate::Stamps;

/// Literal builders shared by the record tests.
pub(crate) struct Fixture;

impl Fixture {
    /// Fixed stamps with a venue time one millisecond before the wall time.
    pub(crate) fn stamps() -> Stamps {
        Stamps::new(MonoInstant::new(42), WallMs::new(1_700_000_000_001), Some(WallMs::new(1_700_000_000_000)))
    }

    /// A level from raw mantissas.
    pub(crate) fn lvl(px: i64, sz: i64) -> Level {
        Level::new(Pxx::from_mantissa(px), Qty::from_mantissa(sz))
    }

    /// An execution from raw mantissas.
    pub(crate) fn exec(px: i64, sz: i64) -> Exec {
        Exec::new(Pxx::from_mantissa(px), Qty::from_mantissa(sz))
    }
}
