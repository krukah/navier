//! The recorded events calibration reads, decoded from the tier-1 journal via the `record`
//! crate — the canonical Rust decoder `sim` itself uses, not a parallel reimplementation.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use crate::ResearchError;
use base::AssetId;
use record::{AssetCtxRecord, BboRecord, Frame, JournalReader, L2SnapshotRecord, TradeRecord, kind};

/// A decoded journal record — the market-data kinds calibration and transcode consume. Own
/// order/fill and control frames are skipped (calibration does not read them).
#[derive(Clone, Debug)]
pub enum Record {
    /// A public trade print.
    Trade(TradeRecord),
    /// A best-bid/offer update.
    Bbo(BboRecord),
    /// A full L2 snapshot.
    Snapshot(L2SnapshotRecord),
    /// A funding / asset-context update.
    Ctx(AssetCtxRecord),
}

impl Record {
    /// The instrument this record describes.
    #[must_use]
    pub fn asset(&self) -> AssetId {
        match self {
            Self::Trade(r) => r.asset(),
            Self::Bbo(r) => r.asset(),
            Self::Snapshot(r) => r.asset(),
            Self::Ctx(r) => r.asset(),
        }
    }

    /// The wall-clock stamp in Unix milliseconds — the only cross-record absolute clock, used
    /// for the session span and (in transcode) the UTC date partition.
    #[must_use]
    pub fn wall_ms(&self) -> u64 {
        match self {
            Self::Trade(r) => r.stamps().wall().millis(),
            Self::Bbo(r) => r.stamps().wall().millis(),
            Self::Snapshot(r) => r.stamps().wall().millis(),
            Self::Ctx(r) => r.stamps().wall().millis(),
        }
    }

    /// Decode one frame into a market-data record, or `None` for an ignored kind or a
    /// malformed/truncated payload.
    fn decode(frame: &Frame) -> Option<Self> {
        match frame.tag() {
            kind::TRADE => TradeRecord::decode(frame.payload()).map(Self::Trade),
            kind::BBO => BboRecord::decode(frame.payload()).map(Self::Bbo),
            kind::L2_SNAPSHOT => L2SnapshotRecord::decode(frame.payload()).map(Self::Snapshot),
            kind::ASSET_CTX => AssetCtxRecord::decode(frame.payload()).map(Self::Ctx),
            _ => None,
        }
    }

    /// Decode every market-data frame in a journal into a flat list (a session fits in memory). A
    /// truncated trailing frame reads as a clean end-of-stream, per the journal format.
    pub fn load(path: impl AsRef<Path>) -> Result<Vec<Self>, ResearchError> {
        let path = path.as_ref();
        let file = File::open(path).map_err(|source| ResearchError::Open {
            path: path.to_path_buf(),
            source,
        })?;
        let (_header, mut reader) = JournalReader::open(BufReader::new(file))?;
        let mut out = Vec::new();
        while let Some(frame) = reader.next_frame()? {
            if let Some(rec) = Self::decode(&frame) {
                out.push(rec);
            }
        }
        Ok(out)
    }
}
