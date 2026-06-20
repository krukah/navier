//! The recorder drain: maps normalized `MarketEvent`s onto journal frames. Consumes the
//! event stream off the hot path (a control-plane / low-priority drain — RESEARCH §1) and
//! never perturbs the engine. Events the read path does not yet produce are ignored.

use std::io::Write;

use base::WallMs;
use venue::MarketEvent;

use crate::*;

/// Writes a versioned journal from the live event stream.
pub struct Recorder<W: Write> {
    journal: JournalWriter<W>,
}

impl<W: Write> Recorder<W> {
    /// Open a recorder over `writer`, emitting the segment header.
    pub fn new(writer: W, header: SegmentHeader) -> Result<Self, RecordError> {
        Ok(Self {
            journal: JournalWriter::create(writer, header)?,
        })
    }

    /// Append one event. `now` supplies the wall stamp for events that don't carry their
    /// own (only `L2Snapshot` does today). Variants the read path doesn't yet emit (funding,
    /// own order/fill) are skipped.
    pub fn record(&mut self, event: &MarketEvent, now: WallMs) -> Result<(), RecordError> {
        match event {
            MarketEvent::L2Snapshot {
                asset,
                bids,
                asks,
                t_mono,
                t_wall,
            } => {
                let rec = L2SnapshotRecord::new(
                    Stamps::new(*t_mono, *t_wall, None),
                    *asset,
                    bids.clone(),
                    asks.clone(),
                );
                self.journal.append(
                    kind::L2_SNAPSHOT,
                    L2SnapshotRecord::SCHEMA_VERSION,
                    &rec.encode(),
                )
            }
            MarketEvent::Bbo {
                asset,
                bid,
                ask,
                t_mono,
            } => {
                let rec = BboRecord::new(Stamps::new(*t_mono, now, None), *asset, *bid, *ask);
                self.journal
                    .append(kind::BBO, BboRecord::SCHEMA_VERSION, &rec.encode())
            }
            MarketEvent::Trade { trade, t_mono } => {
                let rec = TradeRecord::new(
                    Stamps::new(*t_mono, now, None),
                    trade.asset,
                    trade.aggressor,
                    trade.exec,
                );
                self.journal
                    .append(kind::TRADE, TradeRecord::SCHEMA_VERSION, &rec.encode())
            }
            MarketEvent::FundingCtx {
                asset,
                oracle,
                mark,
                funding,
                t_mono,
            } => {
                let rec = AssetCtxRecord::new(
                    Stamps::new(*t_mono, now, None),
                    *asset,
                    *oracle,
                    *mark,
                    *funding,
                );
                self.journal.append(
                    kind::ASSET_CTX,
                    AssetCtxRecord::SCHEMA_VERSION,
                    &rec.encode(),
                )
            }
            _ => Ok(()),
        }
    }

    /// Flush buffered bytes to the underlying writer.
    pub fn flush(&mut self) -> Result<(), RecordError> {
        self.journal.flush()
    }

    /// Recover the underlying writer.
    pub fn into_inner(self) -> W {
        self.journal.into_inner()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::{AssetId, Exec, Level, MonoInstant, Price, Qty, Side};
    use venue::Trade;

    fn header() -> SegmentHeader {
        SegmentHeader::new(MonoInstant::new(0), WallMs::new(0))
    }

    #[test]
    fn records_then_reads_back() {
        let snapshot = MarketEvent::L2Snapshot {
            asset: AssetId::new(0),
            bids: vec![Level::new(Price::from_mantissa(100), Qty::from_mantissa(1))],
            asks: vec![Level::new(Price::from_mantissa(101), Qty::from_mantissa(2))],
            t_mono: MonoInstant::new(1),
            t_wall: WallMs::new(7),
        };
        let trade = MarketEvent::Trade {
            trade: Trade {
                asset: AssetId::new(0),
                aggressor: Side::Bid,
                exec: Exec::new(Price::from_mantissa(100), Qty::from_mantissa(3)),
            },
            t_mono: MonoInstant::new(2),
        };
        let mut recorder = Recorder::new(Vec::new(), header()).unwrap();
        recorder.record(&snapshot, WallMs::new(9)).unwrap();
        recorder.record(&trade, WallMs::new(9)).unwrap();
        recorder.flush().unwrap();
        let bytes = recorder.into_inner();

        let (_, mut reader) = JournalReader::open(bytes.as_slice()).unwrap();
        let first = reader.next_frame().unwrap().unwrap();
        assert_eq!(first.tag(), kind::L2_SNAPSHOT);
        let second = reader.next_frame().unwrap().unwrap();
        assert_eq!(second.tag(), kind::TRADE);
        let decoded = TradeRecord::decode(second.payload()).unwrap();
        assert_eq!(decoded.exec().qty(), Qty::from_mantissa(3));
        assert_eq!(decoded.stamps().mono(), MonoInstant::new(2));
        assert!(reader.next_frame().unwrap().is_none());
    }
}
