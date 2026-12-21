//! Crash-tolerant journal reader.

use std::io::Read;

use crate::journal::Frame;
use crate::journal::ReadExt;
use crate::record_error::RecordError;
use crate::segment_header::SegmentHeader;

/// Journal reader. Opens the segment header, then yields frames until clean (or
/// truncated) end-of-stream — a truncated trailing frame (process killed mid-append)
/// reads as clean end-of-stream rather than an error.
pub struct JournalReader<R> {
    inner: R,
}

impl<R> JournalReader<R>
where
    R: Read,
{
    /// Read and validate the segment header, returning it alongside the reader.
    pub fn open(mut inner: R) -> Result<(SegmentHeader, Self), RecordError> {
        let header = SegmentHeader::read_from(&mut inner)?;
        Ok((header, Self { inner }))
    }

    /// The next frame, or `None` at end-of-stream (including a truncated trailing frame
    /// from an uncleanly killed process).
    pub fn next_frame(&mut self) -> Result<Option<Frame>, RecordError> {
        let Some(len) = self.read_opt::<4>()?.map(u32::from_le_bytes) else {
            return Ok(None);
        };
        let Some(head) = self.read_opt::<2>()? else {
            return Ok(None);
        };
        let mut payload = vec![0u8; len as usize];
        if self.inner_mut().read_exact_opt(&mut payload)? {
            Ok(Some(Frame::new(head[0], head[1], payload)))
        } else {
            Ok(None)
        }
    }

    fn read_opt<const N: usize>(&mut self) -> Result<Option<[u8; N]>, RecordError> {
        let mut buf = [0u8; N];
        Ok(self.inner_mut().read_exact_opt(&mut buf)?.then_some(buf))
    }

    fn inner_mut(&mut self) -> &mut R {
        &mut self.inner
    }
}
