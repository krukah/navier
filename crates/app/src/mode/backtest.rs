//! The `backtest` subcommand: replay a recorded journal through the **full** engine `Pipeline`
//! against the `sim` venue and report P&L (RESEARCH §2–3). The Pipeline is the same one live
//! runs, so a strategy proven here behaves identically live (parity). v1 uses the reference
//! `MicroPricer` (a placeholder) to prove the loop; the calibrated MM replaces it. Needs a
//! recorded **WS journal** — the l2Book archive has no trade tape, so it cannot drive fills.

use std::io::{BufReader, BufWriter, Write};

use anyhow::{Context, Result, bail};
use base::{AssetId, Exec, MonoInstant, Notional, Pxx, Qty, StrategyId};
use engine::Pipeline;
use oms::Oms;
use risk::Limits;
use sim::{FeeModel, Fees, FillKind, JournalSource, Latency, Ledger, MarginModel, SimVenue};
use strategy::{Budget, MicroPricer, MmParams};
use venue::{MarketDataSource, MarketEvent};

use crate::calibration::Calibration;
use crate::session::{configured_universe, take_network};

/// Replay a recorded journal through the full pipeline and report P&L.
///
/// The per-event sequence keeps causality: fills from the previous step feed the pipeline first,
/// then this event's reaction is placed (live at `now + action_latency`, strictly after `now`),
/// then this event is matched — so an order can never fill the trade it reacted to.
pub(crate) async fn run(args: Vec<String>) -> Result<()> {
    let (network, rest) = take_network(args);
    let mut rest = rest.into_iter();
    let path = rest.next().context(
        "usage: navier backtest [testnet|mainnet] <journal> [--fills maker|immediate] [--out csv]",
    )?;
    let mut fill = FillKind::Maker;
    let mut out: Option<String> = None;
    let mut collateral = 10_000.0;
    while let Some(flag) = rest.next() {
        match flag.as_str() {
            "--fills" => {
                fill = match rest.next().as_deref() {
                    Some("immediate") => FillKind::Immediate,
                    Some("maker") | None => FillKind::Maker,
                    Some(other) => bail!("unknown --fills {other:?} (maker|immediate)"),
                }
            }
            "--out" => out = rest.next(),
            "--collateral" => {
                collateral = rest
                    .next()
                    .as_deref()
                    .and_then(|s| s.parse().ok())
                    .context("--collateral expects a USD number")?
            }
            other => bail!("unknown backtest flag {other:?}"),
        }
    }

    let universe = configured_universe(network).await?;
    let config = Calibration::load("config/calibration.toml")?.to_substrate_config(&universe);
    let assets: Vec<AssetId> = universe.instruments().iter().map(|i| i.asset()).collect();

    // Placeholder ladder + risk/budget/oms — proves the loop, not a calibrated strategy.
    let px = |v: f64| Pxx::from_mantissa((v * 1e8) as i64);
    let qty = |v: f64| Qty::from_mantissa((v * 1e8) as i64);
    let usd = |v: f64| Notional::of(px(v), qty(1.0));
    let params = MmParams::new(px(0.5), px(0.5), 3, qty(0.01), px(0.0));
    let maker = MicroPricer::new(StrategyId::new(1), assets, params);
    let budget = Budget::new(8, usd(1_000_000.0));
    let limits = Limits::new(500, qty(100.0), usd(1_000_000.0), qty(100.0));
    let oms = Oms::new(px(0.01), qty(0.001));
    let mut pipeline = Pipeline::with_config(vec![maker], budget, limits, oms, config);

    // Placeholder fees (maker SIGN is TODO-VERIFY vs HL) + a 5ms-each-way action/feed latency.
    let maker_rate = 0.0001;
    let fees = Fees::new(maker_rate, 0.000_35);
    let mut venue = SimVenue::new(fill, Latency::new(5_000_000, 5_000_000));
    let mut ledger = Ledger::with_collateral(collateral);
    let margin = MarginModel::new(&universe);

    let mut source = JournalSource::open(BufReader::new(std::fs::File::open(&path)?))?;
    let events = run_backtest(
        &mut pipeline,
        &mut venue,
        &mut ledger,
        &fees,
        &margin,
        &mut source,
    );

    println!(
        "backtest {path} — {events} events, fills {fill:?}, universe {:?}",
        universe.coins()
    );
    println!("{}", ledger.report(venue.placed(), maker_rate));
    if let Some(out) = out {
        let mut w = BufWriter::new(std::fs::File::create(&out)?);
        writeln!(w, "t_mono,equity")?;
        for (t, e) in ledger.equity_curve() {
            writeln!(w, "{},{e}", t.nanos())?;
        }
        w.flush()?;
        println!("equity curve → {out}");
    }
    Ok(())
}

/// The monotonic ordering key carried by every market event.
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

/// Drive the closed backtest loop over `source`, folding fills/funding/marks into `ledger`, and
/// return the event count. The per-event sequence keeps causality: previous-step fills feed the
/// pipeline first, then this event's reaction is placed (live strictly after `now`), then this
/// event is matched — so an order can never fill the trade it reacted to.
fn run_backtest<S>(
    pipeline: &mut Pipeline<MicroPricer>,
    venue: &mut SimVenue<Latency>,
    ledger: &mut Ledger,
    fees: &Fees,
    margin: &MarginModel,
    source: &mut S,
) -> u64
where
    S: MarketDataSource,
{
    let mut pending: Vec<MarketEvent> = Vec::new();
    let mut events = 0u64;
    while let Some(event) = source.poll() {
        let t = event_mono(&event);
        if !pending.is_empty() {
            let plans = pipeline.on_events(&pending, t);
            venue.apply_plan(&plans, t);
            pending.clear();
        }
        let plans = pipeline.on_events(std::slice::from_ref(&event), t);
        venue.apply_plan(&plans, t);
        let fills = venue.on_event(&event, t);
        for f in &fills {
            if let MarketEvent::OwnFill {
                asset,
                side,
                price,
                qty,
                ..
            } = f
            {
                let fee = fees.maker_fee(Exec::new(*price, *qty));
                ledger.on_fill(*asset, *side, *price, *qty, fee);
            }
        }
        if let MarketEvent::FundingCtx {
            asset,
            oracle,
            mark,
            funding,
            t_mono,
        } = &event
        {
            ledger.accrue_funding(*asset, *oracle, *funding, *t_mono);
            ledger.mark(*asset, *mark);
        }
        ledger.sample_equity(t);
        // Forced liquidation: marks just moved, so check the cross-margin floor. A blown-up account
        // is flattened and the run stops — PnL past the wall would poison config comparisons.
        if ledger.is_liquidatable(margin) {
            ledger.liquidate();
            ledger.sample_equity(t);
            events += 1;
            break;
        }
        pending = fills;
        events += 1;
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::{Level, Side, WallMs};
    use record::{
        AssetCtxRecord, JournalWriter, L2SnapshotRecord, SegmentHeader, Stamps, TradeRecord, kind,
    };
    use signal::SubstrateConfig;

    fn p(v: f64) -> Pxx {
        Pxx::from_mantissa((v * 1e8) as i64)
    }

    fn q(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    fn lvl(price: f64, size: f64) -> Level {
        Level::new(p(price), q(size))
    }

    fn configured() -> base::Universe {
        base::Universe::new(vec![
            base::Instrument::builder(BTC, "BTC")
                .sz_decimals(5)
                .max_leverage(50)
                .build(),
        ])
    }

    fn stamps(mono: u64) -> Stamps {
        Stamps::new(MonoInstant::new(mono), WallMs::new(mono), None)
    }

    const BTC: AssetId = AssetId::new(0);

    /// A synthetic session: snapshot (microprice 100.3) → asset-ctx (unlocks quoting, mark 100.25)
    /// → a sell crossing the maker's quoted bid (100.2, inside the spread ⇒ no queue ahead).
    fn journal() -> Vec<u8> {
        let mut buf = Vec::new();
        let mut w = JournalWriter::create(
            &mut buf,
            SegmentHeader::new(MonoInstant::new(0), WallMs::new(0)),
        )
        .unwrap();
        let snap =
            L2SnapshotRecord::new(stamps(1), BTC, vec![lvl(100.0, 3.0)], vec![lvl(100.5, 2.0)]);
        w.append(kind::L2_SNAPSHOT, 1, &snap.encode()).unwrap();
        let ctx = AssetCtxRecord::new(stamps(2), BTC, p(100.25), p(100.25), 0);
        w.append(kind::ASSET_CTX, 1, &ctx.encode()).unwrap();
        let trade = TradeRecord::new(stamps(3), BTC, Side::Ask, Exec::new(p(100.2), q(1.0)));
        w.append(kind::TRADE, 1, &trade.encode()).unwrap();
        w.flush().unwrap();
        buf
    }

    #[test]
    fn the_full_loop_quotes_then_fills_against_a_crossing_trade() {
        let buf = journal();
        let mut source = JournalSource::open(buf.as_slice()).unwrap();
        let usd = Notional::of(p(1_000_000.0), q(1.0));
        let maker = MicroPricer::new(
            StrategyId::new(1),
            vec![BTC],
            MmParams::new(p(0.1), p(0.1), 1, q(1.0), p(0.0)),
        );
        let mut pipeline = Pipeline::with_config(
            vec![maker],
            Budget::new(8, usd),
            Limits::new(500, q(100.0), usd, q(100.0)),
            Oms::new(p(0.01), q(0.001)),
            SubstrateConfig::default(),
        );
        // Zero latency: an order placed at t=2 is live for the t=3 trade (strict > gate still holds).
        let mut venue = SimVenue::new(FillKind::Maker, Latency::zero());
        // Seed collateral so the small test position doesn't trip the cross-margin floor.
        let mut ledger = Ledger::with_collateral(10_000.0);
        let fees = Fees::new(0.0001, 0.000_35);
        let margin = MarginModel::new(&configured());

        let events = run_backtest(
            &mut pipeline,
            &mut venue,
            &mut ledger,
            &fees,
            &margin,
            &mut source,
        );

        assert_eq!(events, 3);
        let report = ledger.report(venue.placed(), 0.0001);
        assert!(report.placed > 0, "the maker should have quoted");
        assert_eq!(
            report.fills, 1,
            "the sell crosses our resting bid exactly once"
        );
        assert_eq!(report.per_asset[0].position, 1.0, "a filled bid ⇒ long 1");
    }
}
