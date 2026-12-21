use base::{AssetId, Exec, Instrument, Level, MonoInstant, Notional, Pxx, Qty, Side, StrategyId, Universe, WallMs};
use engine::Pipeline;
use oms::Oms;
use record::{AssetCtxRecord, JournalWriter, L2SnapshotRecord, SegmentHeader, Stamps, TradeRecord, kind};
use risk::Limits;
use signal::SubstrateConfig;
use sim::{Fees, FillKind, JournalSource, Latency, Ledger, MarginModel, SimVenue};
use strategy::{Budget, MicroPricer, MmParams};

use crate::from_decimal::FromDecimal;
use crate::mode::Backtest;

const BTC: AssetId = AssetId::new(0);

/// A synthetic one-asset session and its universe.
struct Fixture;

impl Fixture {
    fn level(price: f64, size: f64) -> Level {
        Level::new(Pxx::from_f64(price), Qty::from_f64(size))
    }

    fn universe() -> Universe {
        Universe::new(vec![Instrument::builder(BTC, "BTC").sz_decimals(5).max_leverage(50).build()])
    }

    fn stamps(mono: u64) -> Stamps {
        Stamps::new(MonoInstant::new(mono), WallMs::new(mono), None)
    }

    /// Snapshot (microprice 100.3) → asset-ctx (unlocks quoting, mark 100.25) → a sell crossing the
    /// maker's quoted bid (100.2, inside the spread, so no queue ahead).
    fn journal() -> Vec<u8> {
        let mut buf = Vec::new();
        let header = SegmentHeader::new(MonoInstant::new(0), WallMs::new(0));
        let mut w = JournalWriter::create(&mut buf, header).unwrap();
        let snap =
            L2SnapshotRecord::new(Self::stamps(1), BTC, vec![Self::level(100.0, 3.0)], vec![Self::level(100.5, 2.0)]);
        w.append(kind::L2_SNAPSHOT, 1, &snap.encode()).unwrap();
        let mark = Pxx::from_f64(100.25);
        let ctx = AssetCtxRecord::new(Self::stamps(2), BTC, mark, mark, 0);
        w.append(kind::ASSET_CTX, 1, &ctx.encode()).unwrap();
        let trade =
            TradeRecord::new(Self::stamps(3), BTC, Side::Ask, Exec::new(Pxx::from_f64(100.2), Qty::from_f64(1.0)));
        w.append(kind::TRADE, 1, &trade.encode()).unwrap();
        w.flush().unwrap();
        buf
    }
}

#[test]
fn the_full_loop_quotes_then_fills_against_a_crossing_trade() {
    let buf = Fixture::journal();
    let mut source = JournalSource::open(buf.as_slice()).unwrap();
    let (px, qty) = (Pxx::from_f64, Qty::from_f64);
    let usd = Notional::from_f64(1_000_000.0);
    let maker = MicroPricer::new(StrategyId::new(1), vec![BTC], MmParams::new(px(0.1), px(0.1), 1, qty(1.0), px(0.0)));
    let mut pipeline = Pipeline::with_config(
        vec![maker],
        Budget::new(8, usd),
        Limits::new(500, qty(100.0), usd, qty(100.0)),
        Oms::new(px(0.01), qty(0.001)),
        SubstrateConfig::default(),
    );
    // Zero latency: an order placed at t=2 is live for the t=3 trade (strict > gate still holds).
    let mut venue = SimVenue::new(FillKind::Maker, Latency::zero());
    // Seed collateral so the small test position doesn't trip the cross-margin floor.
    let mut ledger = Ledger::with_collateral(10_000.0);
    let fees = Fees::new(0.0001, 0.000_35);
    let margin = MarginModel::new(&Fixture::universe());

    let events = Backtest::simulate(&mut pipeline, &mut venue, &mut ledger, &fees, &margin, &mut source);

    assert_eq!(events, 3);
    let report = ledger.report(venue.placed(), 0.0001);
    assert!(report.placed() > 0, "the maker should have quoted");
    assert_eq!(report.fills(), 1, "the sell crosses our resting bid exactly once");
    assert_eq!(report.per_asset()[0].position(), 1.0, "a filled bid ⇒ long 1");
}
