//! An in-memory `venue` that replays a recorded journal (RESEARCH §2–3).

use std::io::Read;

use base::MonoInstant;
use record::{
    AssetCtxRecord, BboRecord, Frame, JournalReader, L2SnapshotRecord, RecordError, TradeRecord,
    kind,
};
use venue::{MarketDataSource, MarketEvent, Trade};

use crate::replay::VirtualClock;

/// A [`MarketDataSource`] backed by a recorded journal: it decodes each frame back into the
/// same normalized [`MarketEvent`] the live feed produced and advances a [`VirtualClock`] to
/// the event's recorded `t_mono`, so replaying a session reproduces the exact tick boundaries
/// the engine saw live (RESEARCH §3). Swapping this for the live Hyperliquid venue is a
/// composition-root choice in `app`, not a code change in the engine.
///
/// Market-data frames (L2 snapshot, BBO, trade, funding/asset-ctx) replay; own-order/fill and
/// control frames are skipped here — own-state replay belongs to the OMS path, and control
/// transitions drive the connectivity state machine, not the book.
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
                    trade: Trade {
                        asset: r.asset(),
                        aggressor: r.side(),
                        exec: r.exec(),
                    },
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
}

/// The engine receive time carried by every event (its replay ordering key).
fn event_mono(event: &MarketEvent) -> MonoInstant {
    match event {
        MarketEvent::L2Snapshot { t_mono, .. }
        | MarketEvent::Bbo { t_mono, .. }
        | MarketEvent::Trade { t_mono, .. }
        | MarketEvent::FundingCtx { t_mono, .. }
        | MarketEvent::OwnOrderUpdate { t_mono, .. }
        | MarketEvent::OwnFill { t_mono, .. } => *t_mono,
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
            let frame = self.reader.next_frame().ok()??;
            if let Some(event) = Self::decode(&frame) {
                self.clock.set(event_mono(&event));
                return Some(event);
            }
        }
    }
}
