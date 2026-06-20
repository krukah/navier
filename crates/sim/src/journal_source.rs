//! An in-memory `venue` that replays a recorded journal (RESEARCH §2–3).

use std::io::Read;

use base::MonoInstant;
use record::{
    AssetCtxRecord, BboRecord, Frame, JournalReader, L2SnapshotRecord, RecordError, TradeRecord,
    kind,
};
use venue::{MarketDataSource, MarketEvent, Trade};

use crate::virtual_clock::VirtualClock;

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

#[cfg(test)]
mod tests {
    use super::*;
    use base::{AssetId, Clock, Exec, Level, Price, Qty, Side, WallMs};
    use book::Book;
    use record::{JournalWriter, SegmentHeader, Stamps};

    fn lvl(px: i64, sz: i64) -> Level {
        Level::new(Price::from_mantissa(px), Qty::from_mantissa(sz))
    }

    fn stamps(mono: u64) -> Stamps {
        Stamps::new(
            MonoInstant::new(mono),
            WallMs::new(1_700_000_000_000 + mono),
            None,
        )
    }

    /// A small recorded session: snapshot, a control frame (skipped on replay), trade, BBO,
    /// asset-ctx — anchored at mono 1_000.
    fn journal() -> Vec<u8> {
        let mut buf = Vec::new();
        let mut w = JournalWriter::create(
            &mut buf,
            SegmentHeader::new(MonoInstant::new(1_000), WallMs::new(0)),
        )
        .unwrap();
        let snap = L2SnapshotRecord::new(
            stamps(1_001),
            AssetId::new(0),
            vec![lvl(10_000_000_000, 300_000_000)],
            vec![lvl(10_050_000_000, 200_000_000)],
        );
        w.append(kind::L2_SNAPSHOT, 1, &snap.encode()).unwrap();
        w.append(kind::CONTROL, 1, b"skipme").unwrap(); // not market data → skipped
        let trade = TradeRecord::new(
            stamps(1_002),
            AssetId::new(0),
            Side::Ask,
            Exec::new(
                Price::from_mantissa(10_050_000_000),
                Qty::from_mantissa(100_000_000),
            ),
        );
        w.append(kind::TRADE, 1, &trade.encode()).unwrap();
        let bbo = BboRecord::new(
            stamps(1_003),
            AssetId::new(0),
            Some(lvl(10_010_000_000, 100_000_000)),
            Some(lvl(10_050_000_000, 100_000_000)),
        );
        w.append(kind::BBO, 1, &bbo.encode()).unwrap();
        let ctx = AssetCtxRecord::new(
            stamps(1_004),
            AssetId::new(0),
            Price::from_mantissa(10_025_000_000),
            Price::from_mantissa(10_030_000_000),
            1_250,
        );
        w.append(kind::ASSET_CTX, 1, &ctx.encode()).unwrap();
        w.flush().unwrap();
        buf
    }

    #[test]
    fn replays_market_events_and_skips_non_market_frames() {
        let buf = journal();
        let mut source = JournalSource::open(buf.as_slice()).unwrap();
        let kinds: Vec<_> = std::iter::from_fn(|| source.poll())
            .map(|e| match e {
                MarketEvent::L2Snapshot { .. } => "snap",
                MarketEvent::Bbo { .. } => "bbo",
                MarketEvent::Trade { .. } => "trade",
                MarketEvent::FundingCtx { .. } => "ctx",
                _ => "other",
            })
            .collect();
        // The control frame is absent; the four market-data frames replay in recorded order.
        assert_eq!(kinds, ["snap", "trade", "bbo", "ctx"]);
    }

    #[test]
    fn virtual_clock_advances_to_each_events_recorded_time() {
        let buf = journal();
        let mut source = JournalSource::open(buf.as_slice()).unwrap();
        let clock = source.clock();
        assert_eq!(clock.now(), MonoInstant::new(1_000)); // seeded at the anchor
        source.poll();
        assert_eq!(clock.now(), MonoInstant::new(1_001)); // snapshot
        source.poll();
        assert_eq!(clock.now(), MonoInstant::new(1_002)); // trade (control was skipped)
        while source.poll().is_some() {}
        assert_eq!(clock.now(), MonoInstant::new(1_004)); // last event; stays put at end
    }

    #[test]
    fn replayed_snapshot_reconstructs_the_book() {
        let buf = journal();
        let mut source = JournalSource::open(buf.as_slice()).unwrap();
        let mut book = Book::new();
        while let Some(event) = source.poll() {
            if let MarketEvent::L2Snapshot { bids, asks, .. } = event {
                book.apply_snapshot(&bids, &asks);
            }
        }
        assert_eq!(book.best_bid(), Some(lvl(10_000_000_000, 300_000_000)));
        assert_eq!(book.best_ask(), Some(lvl(10_050_000_000, 200_000_000)));
    }
}
