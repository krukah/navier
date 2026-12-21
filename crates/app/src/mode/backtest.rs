//! The `backtest` subcommand: replay a recorded journal through the full engine `Pipeline` against
//! the `sim` venue and report P&L. The Pipeline is the one live runs, so a strategy proven here
//! behaves identically live. Needs a recorded WS journal: the l2Book archive has no trade tape.

use std::io::{BufReader, BufWriter, Write};
use std::path::PathBuf;

use base::{AssetId, Exec, MonoInstant, Notional, Pxx, Qty, StrategyId};
use engine::Pipeline;
use oms::Oms;
use risk::Limits;
use sim::{FeeModel, Fees, FillKind, JournalSource, Latency, Ledger, MarginModel, SimVenue};
use strategy::{Budget, MicroPricer, MmParams};
use venue::{MarketDataSource, MarketEvent};

use crate::app_error::AppError;
use crate::calibration::Calibration;
use crate::cli_args::CliArgs;
use crate::command::Command;
use crate::from_decimal::FromDecimal;
use crate::session::Session;

/// `navier backtest [testnet|mainnet] <journal> [--fills maker|taker] [--out csv] [--collateral usd]`.
pub(crate) struct Backtest {
    session: Session,
    path: PathBuf,
    fill: FillKind,
    out: Option<PathBuf>,
    collateral: f64,
}

impl Backtest {
    pub(crate) async fn run(args: CliArgs) -> Result<(), AppError> {
        Self::parse(args)?.execute().await
    }

    fn parse(mut args: CliArgs) -> Result<Self, AppError> {
        let session = Session::new(args.network());
        let mut rest = args.into_inner().into_iter();
        let path = PathBuf::from(rest.next().ok_or(AppError::Usage(Command::Backtest))?);
        let mut backtest = Self {
            session,
            path,
            fill: FillKind::Maker,
            out: None,
            collateral: 10_000.0,
        };
        while let Some(flag) = rest.next() {
            match flag.as_str() {
                "--fills" => {
                    *backtest.fill_mut() = match rest.next().as_deref() {
                        Some("taker") => FillKind::Taker,
                        Some("maker") | None => FillKind::Maker,
                        Some(other) => return Err(AppError::UnknownFills(other.into())),
                    }
                }
                "--out" => *backtest.out_mut() = rest.next().map(PathBuf::from),
                "--collateral" => {
                    let value = rest.next().ok_or(AppError::Usage(Command::Backtest))?;
                    *backtest.collateral_mut() =
                        value.parse().map_err(|_| AppError::NotANumber(value.as_str().into()))?;
                }
                other => {
                    return Err(AppError::UnknownFlag {
                        command: Command::Backtest,
                        flag: other.into(),
                    });
                }
            }
        }
        Ok(backtest)
    }

    async fn execute(self) -> Result<(), AppError> {
        let universe = self.session().universe().await?;
        let config = Calibration::load("config/calibration.toml")?.to_substrate_config(&universe);
        let assets = universe
            .instruments()
            .iter()
            .map(base::Instrument::asset)
            .collect::<Vec<AssetId>>();

        // Placeholder ladder + risk/budget/oms — proves the loop, not a calibrated strategy.
        let (px, qty, usd) = (Pxx::from_f64, Qty::from_f64, Notional::from_f64);
        let params = MmParams::new(px(0.5), px(0.5), 3, qty(0.01), px(0.0));
        let maker = MicroPricer::new(StrategyId::new(1), assets, params);
        let budget = Budget::new(8, usd(1_000_000.0));
        let limits = Limits::new(500, qty(100.0), usd(1_000_000.0), qty(100.0));
        let oms = Oms::new(px(0.01), qty(0.001));
        let mut pipeline = Pipeline::with_config(vec![maker], budget, limits, oms, config);

        // Placeholder fees (the maker rate's sign is unverified against HL) and 5ms each-way latency.
        let maker_rate = 0.0001;
        let fees = Fees::new(maker_rate, 0.000_35);
        let mut venue = SimVenue::new(self.fill(), Latency::new(5_000_000, 5_000_000));
        let mut ledger = Ledger::with_collateral(self.collateral());
        let margin = MarginModel::new(&universe);

        let file = std::fs::File::open(self.path()).map_err(|source| AppError::Read {
            path: self.path().clone(),
            source,
        })?;
        let mut source = JournalSource::open(BufReader::new(file))?;
        let events = Self::simulate(&mut pipeline, &mut venue, &mut ledger, &fees, &margin, &mut source);

        let mut stdout = std::io::stdout().lock();
        writeln!(
            stdout,
            "backtest {} — {events} events, fills {:?}, universe {:?}",
            self.path().display(),
            self.fill(),
            universe.coins()
        )?;
        writeln!(stdout, "{}", ledger.report(venue.placed(), maker_rate))?;
        if let Some(out) = self.out() {
            let file = std::fs::File::create(out).map_err(|source| AppError::Create {
                path: out.clone(),
                source,
            })?;
            let mut w = BufWriter::new(file);
            writeln!(w, "t_mono,equity")?;
            for (t, e) in ledger.equity_curve() {
                writeln!(w, "{},{e}", t.nanos())?;
            }
            w.flush()?;
            writeln!(stdout, "equity curve → {}", out.display())?;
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

    /// Drive the closed loop over `source`, folding fills/funding/marks into `ledger`, and return the
    /// event count. Previous-step fills feed the pipeline first, then this event's reaction is placed
    /// (live strictly after `now`), then this event is matched: an order never fills its own trigger.
    pub(crate) fn simulate<S>(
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
            let t = Self::event_mono(&event);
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
            // Forced liquidation: a blown-up account is flattened and the run stops, since P&L past
            // the wall would poison config comparisons.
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

    const fn collateral(&self) -> f64 {
        self.collateral
    }

    const fn fill(&self) -> FillKind {
        self.fill
    }

    const fn out(&self) -> Option<&PathBuf> {
        self.out.as_ref()
    }

    const fn path(&self) -> &PathBuf {
        &self.path
    }

    const fn session(&self) -> Session {
        self.session
    }

    fn fill_mut(&mut self) -> &mut FillKind {
        &mut self.fill
    }

    fn out_mut(&mut self) -> &mut Option<PathBuf> {
        &mut self.out
    }

    fn collateral_mut(&mut self) -> &mut f64 {
        &mut self.collateral
    }
}
