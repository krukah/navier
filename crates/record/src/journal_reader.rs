//! Crash-tolerant journal reader.

use std::io::Read;

use crate::frame::Frame;
use crate::framing::read_exact_opt;
use crate::record_error::RecordError;
use crate::segment_header::SegmentHeader;

/// Journal reader. Opens the segment header, then yields frames until clean (or
/// truncated) end-of-stream — a truncated trailing frame (process killed mid-append)
/// reads as clean end-of-stream rather than an error (RESEARCH §1.3).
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
        match read_exact_opt(&mut self.inner, &mut payload)? {
            true => Ok(Some(Frame::new(head[0], head[1], payload))),
            false => Ok(None),
        }
    }

    fn read_opt<const N: usize>(&mut self) -> Result<Option<[u8; N]>, RecordError> {
        let mut buf = [0u8; N];
        Ok(read_exact_opt(&mut self.inner, &mut buf)?.then_some(buf))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framing::kind;
    use crate::journal_writer::JournalWriter;
    use base::{MonoInstant, WallMs};

    fn header() -> SegmentHeader {
        SegmentHeader::new(MonoInstant::new(1_000), WallMs::new(1_700_000_000_000))
    }

    #[test]
    fn header_and_frames_round_trip() {
        let mut buf = Vec::new();
        let mut w = JournalWriter::create(&mut buf, header()).unwrap();
        w.append(kind::TRADE, 1, b"hello").unwrap();
        w.append(kind::BBO, 2, b"").unwrap();
        w.append(kind::L2_SNAPSHOT, 1, &[0xde, 0xad, 0xbe, 0xef])
            .unwrap();
        w.flush().unwrap();
        let (got_header, mut r) = JournalReader::open(buf.as_slice()).unwrap();
        assert_eq!(got_header, header());
        let f0 = r.next_frame().unwrap().unwrap();
        assert_eq!(
            (f0.tag(), f0.version(), f0.payload()),
            (kind::TRADE, 1, b"hello".as_slice())
        );
        let f1 = r.next_frame().unwrap().unwrap();
        assert_eq!(
            (f1.tag(), f1.version(), f1.payload()),
            (kind::BBO, 2, b"".as_slice())
        );
        let f2 = r.next_frame().unwrap().unwrap();
        assert_eq!(f2.payload(), &[0xde, 0xad, 0xbe, 0xef]);
        assert_eq!(r.next_frame().unwrap(), None);
    }

    #[test]
    fn truncated_trailing_frame_reads_as_clean_end() {
        let mut buf = Vec::new();
        let mut w = JournalWriter::create(&mut buf, header()).unwrap();
        w.append(kind::TRADE, 1, b"intact").unwrap();
        w.flush().unwrap();
        // Append a half-written frame: length says 8 bytes, only 3 follow.
        buf.extend_from_slice(&8u32.to_le_bytes());
        buf.extend_from_slice(&[kind::TRADE, 1, 0xaa]);
        let (_, mut r) = JournalReader::open(buf.as_slice()).unwrap();
        assert_eq!(r.next_frame().unwrap().unwrap().payload(), b"intact");
        assert_eq!(r.next_frame().unwrap(), None);
    }

    #[test]
    fn bad_magic_is_rejected() {
        let err = JournalReader::open(b"XXXX....".as_slice());
        assert!(matches!(err, Err(RecordError::BadMagic)));
    }
}
