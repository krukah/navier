//! An in-memory `venue` that replays a recorded journal.

use std::io::Read;

use record::{AssetCtxRecord, BboRecord, Frame, JournalReader, L2SnapshotRecord, RecordError, TradeRecord, kind};
use venue::{MarketDataSource, MarketEvent, Trade};

use crate::replay::{Stamped, VirtualClock};

/// A [`MarketDataSource`] backed by a recorded journal: decodes each frame into the same
/// [`MarketEvent`] the live feed produced and advances a [`VirtualClock`] to its recorded
/// `t_mono`, reproducing live tick boundaries. Market-data frames replay; own-order/fill and
/// control frames are skipped (own-state replay belongs to the OMS path, control frames drive
/// the connectivity state machine, not the book).
pub struct JournalSource<R> {
    reader: JournalReader<R>,
    clock: VirtualClock,
}

impl<R> JournalSource<R>
where
    R: Read,
{
    /// Open a journal, seeding the virtual clock at the segment's monotonic anchor.
    pub fn open(inner: R) -> Result<Self, RecordError> {
        let (header, reader) = JournalReader::open(inner)?;
        Ok(Self {
            reader,
            clock: VirtualClock::new(header.mono_anchor()),
        })
    }

    /// A handle to the replay clock — clone it into the engine so it reads the time this
    /// source drives.
    pub fn clock(&self) -> VirtualClock {
        self.clock.clone()
    }

    const fn virtual_clock(&self) -> &VirtualClock {
        &self.clock
    }

    /// Decode one frame into a market-data event, or `None` for a frame kind this source does
    /// not replay (own-order/fill, control) or a payload that fails to decode.
    fn decode(frame: &Frame) -> Option<MarketEvent> {
        match frame.tag() {
            kind::L2_SNAPSHOT => {
                let r = L2SnapshotRecord::decode(frame.payload())?;
                Some(MarketEvent::L2Snapshot {
                    asset: r.asset(),
                    bids: r.bids().to_vec(),
                    asks: r.asks().to_vec(),
                    t_mono: r.stamps().mono(),
                    t_wall: r.stamps().wall(),
                })
            }
            kind::BBO => {
                let r = BboRecord::decode(frame.payload())?;
                Some(MarketEvent::Bbo {
                    asset: r.asset(),
                    bid: r.bid(),
                    ask: r.ask(),
                    t_mono: r.stamps().mono(),
                })
            }
            kind::TRADE => {
                let r = TradeRecord::decode(frame.payload())?;
                Some(MarketEvent::Trade {
                    trade: Trade::new(r.asset(), r.side(), r.exec()),
                    t_mono: r.stamps().mono(),
                })
            }
            kind::ASSET_CTX => {
                let r = AssetCtxRecord::decode(frame.payload())?;
                Some(MarketEvent::FundingCtx {
                    asset: r.asset(),
                    oracle: r.oracle(),
                    mark: r.mark(),
                    funding: r.funding(),
                    t_mono: r.stamps().mono(),
                })
            }
            _ => None,
        }
    }

    fn reader_mut(&mut self) -> &mut JournalReader<R> {
        &mut self.reader
    }
}

impl<R> MarketDataSource for JournalSource<R>
where
    R: Read,
{
    /// The next replayable event, advancing the clock to its recorded `t_mono` first. A
    /// truncated trailing frame or a read error reads as clean end-of-stream (`None`), and
    /// non-market-data frames are skipped without ending the stream.
    fn poll(&mut self) -> Option<MarketEvent> {
        loop {
            let frame = self.reader_mut().next_frame().ok()??;
            if let Some(event) = Self::decode(&frame) {
                self.virtual_clock().set(event.t_mono());
                return Some(event);
            }
        }
    }
}
