//! Journal framing: a [`SegmentHeader`] followed by length-prefixed frames. The reader
//! is crash-tolerant — a truncated trailing frame (process killed mid-append) reads as
//! clean end-of-stream rather than an error (RESEARCH §1.3).

use std::io::{Read, Write};

use navier_core::{MonoInstant, WallMs};

const MAGIC: [u8; 4] = *b"NVJ1";

/// On-disk journal format version. Bumped when the segment header or framing changes;
/// per-event payload evolution is tracked by the frame's own `schema_version` byte.
pub const FORMAT_VERSION: u16 = 1;

/// Stable per-event-kind tags written in the frame header. The recorder maps each
/// normalized `MarketEvent` kind to one of these.
pub mod kind {
    /// Full L2 snapshot.
    pub const L2_SNAPSHOT: u8 = 0;
    /// Best-bid/offer update.
    pub const BBO: u8 = 1;
    /// Public trade print.
    pub const TRADE: u8 = 2;
    /// Funding / asset-context update.
    pub const ASSET_CTX: u8 = 3;
    /// One of our own order-state updates.
    pub const OWN_ORDER: u8 = 4;
    /// One of our own fills.
    pub const OWN_FILL: u8 = 5;
    /// A control-plane state transition (connect/disconnect/resync/...).
    pub const CONTROL: u8 = 6;
}

/// Errors reading or writing a journal.
#[derive(thiserror::Error, Debug)]
pub enum RecordError {
    /// Underlying I/O failure.
    #[error("journal io error: {0}")]
    Io(#[from] std::io::Error),

    /// The stream did not begin with the navier journal magic.
    #[error("not a navier journal segment (bad magic)")]
    BadMagic,

    /// The segment declares a format version this build does not understand.
    #[error("unsupported journal format version {0}")]
    UnsupportedVersion(u16),
}

/// The opener of every journal segment: format version plus the monotonic/wall anchor
/// pair that lets a reader convert monotonic deltas to absolute time. Instrument set and
/// content hash are deferred (RESEARCH §1.3, TODO).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentHeader {
    version: u16,
    mono_anchor: MonoInstant,
    wall_anchor: WallMs,
}

impl SegmentHeader {
    /// A header for a new segment anchored at `(mono_anchor, wall_anchor)`.
    pub const fn new(mono_anchor: MonoInstant, wall_anchor: WallMs) -> Self {
        Self {
            version: FORMAT_VERSION,
            mono_anchor,
            wall_anchor,
        }
    }

    /// The declared on-disk format version.
    pub const fn version(self) -> u16 {
        self.version
    }

    /// The monotonic anchor for this segment.
    pub const fn mono_anchor(self) -> MonoInstant {
        self.mono_anchor
    }

    /// The wall-clock anchor for this segment.
    pub const fn wall_anchor(self) -> WallMs {
        self.wall_anchor
    }

    fn write_to<W>(self, w: &mut W) -> std::io::Result<()>
    where
        W: Write,
    {
        w.write_all(&MAGIC)?;
        w.write_all(&self.version.to_le_bytes())?;
        w.write_all(&self.mono_anchor.0.to_le_bytes())?;
        w.write_all(&self.wall_anchor.0.to_le_bytes())
    }

    fn read_from<R>(r: &mut R) -> Result<Self, RecordError>
    where
        R: Read,
    {
        let mut magic = [0u8; 4];
        r.read_exact(&mut magic)?;
        if magic != MAGIC {
            return Err(RecordError::BadMagic);
        }
        let version = u16::from_le_bytes(read_array(r)?);
        if version != FORMAT_VERSION {
            return Err(RecordError::UnsupportedVersion(version));
        }
        let mono = MonoInstant(u64::from_le_bytes(read_array(r)?));
        let wall = WallMs(u64::from_le_bytes(read_array(r)?));
        Ok(Self {
            version,
            mono_anchor: mono,
            wall_anchor: wall,
        })
    }
}

/// One decoded frame: the kind [`tag`](Frame::tag), its `schema_version`, and the raw
/// payload bytes (decoded by the per-kind type, e.g. [`crate::TradeRecord`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    tag: u8,
    version: u8,
    payload: Vec<u8>,
}

impl Frame {
    /// The event-kind tag (see [`kind`]).
    pub fn tag(&self) -> u8 {
        self.tag
    }

    /// The payload schema version for this kind.
    pub fn version(&self) -> u8 {
        self.version
    }

    /// The raw payload bytes.
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
}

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
        self.inner
            .write_all(&(payload.len() as u32).to_le_bytes())?;
        self.inner.write_all(&[tag, version])?;
        self.inner.write_all(payload)?;
        Ok(())
    }

    /// Flush buffered bytes to the underlying writer.
    pub fn flush(&mut self) -> Result<(), RecordError> {
        Ok(self.inner.flush()?)
    }

    /// Recover the underlying writer.
    pub fn into_inner(self) -> W {
        self.inner
    }
}

/// Journal reader. Opens the segment header, then yields frames until clean (or
/// truncated) end-of-stream.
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
            true => Ok(Some(Frame {
                tag: head[0],
                version: head[1],
                payload,
            })),
            false => Ok(None),
        }
    }

    fn read_opt<const N: usize>(&mut self) -> Result<Option<[u8; N]>, RecordError> {
        let mut buf = [0u8; N];
        Ok(read_exact_opt(&mut self.inner, &mut buf)?.then_some(buf))
    }
}

/// Fill `buf` exactly, mapping a short/empty read at end-of-stream to `Ok(false)` so the
/// reader stays crash-tolerant.
fn read_exact_opt<R>(r: &mut R, buf: &mut [u8]) -> Result<bool, RecordError>
where
    R: Read,
{
    match r.read_exact(buf) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(RecordError::Io(e)),
    }
}

fn read_array<R, const N: usize>(r: &mut R) -> Result<[u8; N], RecordError>
where
    R: Read,
{
    let mut buf = [0u8; N];
    r.read_exact(&mut buf)?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header() -> SegmentHeader {
        SegmentHeader::new(MonoInstant(1_000), WallMs(1_700_000_000_000))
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
