//! The opener of every journal segment.

use std::io::{Read, Write};

use base::{MonoInstant, WallMs};

use crate::journal::{FORMAT_VERSION, MAGIC, ReadExt};
use crate::record_error::RecordError;

/// The opener of every journal segment: format version plus the monotonic/wall anchor
/// pair that lets a reader convert monotonic deltas to absolute time. Instrument set and
/// content hash are not yet recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentHeader {
    version: u16,
    mono_anchor: MonoInstant,
    wall_anchor: WallMs,
}

impl SegmentHeader {
    /// A header for a new segment anchored at `(mono_anchor, wall_anchor)`.
    #[must_use]
    pub const fn new(mono_anchor: MonoInstant, wall_anchor: WallMs) -> Self {
        Self {
            version: FORMAT_VERSION,
            mono_anchor,
            wall_anchor,
        }
    }

    /// The declared on-disk format version.
    #[must_use]
    pub const fn version(self) -> u16 {
        self.version
    }

    /// The monotonic anchor for this segment.
    #[must_use]
    pub const fn mono_anchor(self) -> MonoInstant {
        self.mono_anchor
    }

    /// The wall-clock anchor for this segment.
    #[must_use]
    pub const fn wall_anchor(self) -> WallMs {
        self.wall_anchor
    }

    pub(crate) fn write_to<W>(self, w: &mut W) -> std::io::Result<()>
    where
        W: Write,
    {
        w.write_all(&MAGIC)?;
        w.write_all(&self.version().to_le_bytes())?;
        w.write_all(&self.mono_anchor().nanos().to_le_bytes())?;
        w.write_all(&self.wall_anchor().millis().to_le_bytes())
    }

    pub(crate) fn read_from<R>(r: &mut R) -> Result<Self, RecordError>
    where
        R: Read,
    {
        let mut magic = [0u8; 4];
        r.read_exact(&mut magic)?;
        if magic != MAGIC {
            return Err(RecordError::BadMagic);
        }
        let version = u16::from_le_bytes(r.read_fixed()?);
        if version != FORMAT_VERSION {
            return Err(RecordError::UnsupportedVersion(version));
        }
        let mono = MonoInstant::new(u64::from_le_bytes(r.read_fixed()?));
        let wall = WallMs::new(u64::from_le_bytes(r.read_fixed()?));
        Ok(Self {
            version,
            mono_anchor: mono,
            wall_anchor: wall,
        })
    }
}
