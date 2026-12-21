//! Append-only journal writer.

use std::io::Write;

use crate::record_error::RecordError;
use crate::segment_header::SegmentHeader;

/// Append-only journal writer. Writes the [`SegmentHeader`] on construction, then frames
/// via [`JournalWriter::append`].
pub struct JournalWriter<W> {
    inner: W,
}

impl<W> JournalWriter<W>
where
    W: Write,
{
    /// Open a segment, writing `header` immediately.
    pub fn create(mut inner: W, header: SegmentHeader) -> Result<Self, RecordError> {
        header.write_to(&mut inner)?;
        Ok(Self { inner })
    }

    /// Append one framed record: `[u32 len][u8 tag][u8 version][payload]`.
    pub fn append(&mut self, tag: u8, version: u8, payload: &[u8]) -> Result<(), RecordError> {
        let len = u32::try_from(payload.len()).map_err(|_| RecordError::FrameTooLarge(payload.len()))?;
        self.inner_mut().write_all(&len.to_le_bytes())?;
        self.inner_mut().write_all(&[tag, version])?;
        self.inner_mut().write_all(payload)?;
        Ok(())
    }

    /// Flush buffered bytes to the underlying writer.
    pub fn flush(&mut self) -> Result<(), RecordError> {
        Ok(self.inner_mut().flush()?)
    }

    /// Recover the underlying writer.
    pub fn into_inner(self) -> W {
        self.inner
    }

    fn inner_mut(&mut self) -> &mut W {
        &mut self.inner
    }
}
