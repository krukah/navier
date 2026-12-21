//! The `trade` subcommand: the live loop. It composes
//! `Reader → ingress ring → Spinner (engine) → egress ring → Execution → ActionSender → venue` and
//! runs the reference `MicroPricer` over it. It places real orders, so it needs the agent key and
//! account address from the environment and defaults to testnet. Every parameter comes from
//! [`TradeConfig`] (`--config <path>`); signal params from `config/calibration.toml`.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base::{AssetId, SignedQty, StrategyId, Universe, WallClock};
use engine::{EgressRx, EgressTx, FeedbackRx, FeedbackTx, IngressRx, IngressTx, Pipeline, Spinner};
use hyperliquid::{AccountState, ActionSender, AgentWallet, DeadMansSwitch, Execution};
use risk::{AccountMargin, MarginGuard, Posture};
use signal::SubstrateConfig;
use strategy::MicroPricer;
use venue::{EngineFeedback, ExecutionSink, MarketEvent};

use crate::app_error::AppError;
use crate::calibration::Calibration;
use crate::cli_args::CliArgs;
use crate::clock::{MonoClock, SystemWall};
use crate::env::Env;
use crate::from_decimal::FromDecimal;
use crate::session::Session;
use crate::trade_config::TradeConfig;

/// The feedback ring's producer, shared by the control-plane tasks that report to the engine.
type SharedFeedback = Arc<Mutex<FeedbackTx>>;

/// `navier trade [testnet|mainnet] [--config <path>]`: the live MM loop, as configured.
pub(crate) struct Trade {
    session: Session,
    agent_key: String,
    account: String,
    config: TradeConfig,
    universe: Universe,
}

impl Trade {
    const CALIBRATION: &str = "config/calibration.toml";

    pub(crate) async fn run(mut args: CliArgs) -> Result<(), AppError> {
        let session = Session::new(args.network());
        let agent_key = Env::AgentKey.read()?;
        let account = Env::AccountAddress.read()?;
        let config_path = args.flag("--config").unwrap_or("config/trade.toml");
        let config = TradeConfig::load(config_path)?;
        let universe = session.universe_of(config.coins()).await?;
        let trade = Self {
            session,
            agent_key,
            account,
            config,
            universe,
        };
        trade.prepare().await;
        tracing::warn!(network = ?session.network(), account = %trade.account(), config = config_path, "trade: LIVE — connecting and placing orders");
        trade.serve().await
    }

    /// Clean slate before quoting: cancel orphans a crashed run left resting (the OMS starts with an
    /// empty believed book), then set per-asset leverage if the config asks for it.
    async fn prepare(&self) {
        match self.cancel_all_resting().await {
            Ok(0) => {}
            Ok(n) => tracing::warn!(n, "startup: cancelled pre-existing resting orders"),
            Err(error) => tracing::warn!(%error, "startup cancel failed (continuing)"),
        }
        if let Some((cross, leverage)) = self.config().margin() {
            match self.set_leverage(cross, leverage).await {
                Ok(()) => tracing::warn!(cross, leverage, "startup: set per-asset leverage"),
                Err(error) => tracing::warn!(%error, "startup set-leverage failed (continuing)"),
            }
        }
    }

    /// Signal params from the calibration artifact if present, else the default priors.
    fn substrate(&self) -> Result<SubstrateConfig, AppError> {
        if Path::new(Self::CALIBRATION).exists() {
            Ok(Calibration::load(Self::CALIBRATION)?.to_substrate_config(self.universe()))
        } else {
            tracing::warn!(path = Self::CALIBRATION, "no calibration file; using default signal priors");
            Ok(SubstrateConfig::default())
        }
    }

    /// Wire the seams and spawn every task, then run the transport until it ends or Ctrl-C.
    async fn serve(self) -> Result<(), AppError> {
        let network = self.session().network();
        // Ingress (reader → engine), egress (engine → control plane), and feedback (control plane →
        // engine: venue rejections and authoritative inventory).
        let (ingress_tx, ingress_rx) = IngressTx::ring(8192);
        let (egress_tx, egress_rx) = EgressTx::ring(1024);
        let (feedback_tx, feedback_rx) = FeedbackTx::ring(1024);
        let feedback_tx: SharedFeedback = Arc::new(Mutex::new(feedback_tx));
        let (action_tx, action_rx) = tokio::sync::mpsc::channel(256);

        let execution = Execution::new(AgentWallet::from_hex(self.agent_key(), network)?, SystemWall, action_tx);
        // A venue rejection loops the refused cloid back so the OMS re-places that rung.
        let reject_feedback = Arc::clone(&feedback_tx);
        let mut sender = ActionSender::new(action_rx, network, move |cloid| {
            if let Ok(mut tx) = reject_feedback.lock() {
                let _ = tx.push(EngineFeedback::Reject(cloid));
            }
        });

        let assets = self
            .universe()
            .instruments()
            .iter()
            .map(base::Instrument::asset)
            .collect::<Vec<AssetId>>();
        let maker = MicroPricer::new(StrategyId::new(1), assets, self.config().mm_params());
        // Seed cloids from the wall clock (×1e6 headroom) so they never collide with a prior session's.
        let mut oms = self.config().oms();
        oms.seed_cloids(u128::from(SystemWall.now_unix_ms().millis()) * 1_000_000);
        let pipeline =
            Pipeline::with_config(vec![maker], self.config().budget(), self.config().limits(), oms, self.substrate()?);
        let spinner = Spinner::new(pipeline, MonoClock::new());

        vitals::Prometheus::serve(Session::metrics_addr());
        tokio::spawn(Self::poll_account(
            self.session(),
            self.account().to_owned(),
            self.universe().clone(),
            feedback_tx,
        ));
        tokio::spawn(Self::poll_fills(self.session(), self.account().to_owned()));
        self.spawn_reader(ingress_tx);
        Self::spawn_engine(spinner, ingress_rx, feedback_rx, egress_tx);
        self.spawn_control_plane(execution, egress_rx);

        // Run until Ctrl-C, then cancel every resting order so a killed process leaves no orphans
        // (the dead-man's switch is volume-gated and off on a fresh account).
        tokio::select! {
            result = sender.run() => Ok(result?),
            _ = tokio::signal::ctrl_c() => {
                tracing::warn!("shutdown: cancelling resting orders");
                match self.cancel_all_resting().await {
                    Ok(n) => tracing::warn!(n, "shutdown: cancelled resting orders; exiting"),
                    Err(error) => tracing::error!(%error, "shutdown cancel failed"),
                }
                Ok(())
            }
        }
    }

    /// Inventory's source of truth: every few seconds, publish the account's margin and positions as
    /// gauges and push each managed instrument's authoritative `szi` (0 when flat) to the engine.
    async fn poll_account(session: Session, user: String, universe: Universe, feedback: SharedFeedback) {
        let info = session.info();
        let guard = MarginGuard::default();
        let mut tick = tokio::time::interval(Duration::from_secs(3));
        loop {
            tick.tick().await;
            let state = match info.account_state(&user).await {
                Ok(state) => state,
                Err(error) => {
                    // A run of these is what makes the dashboard's uPnL/value snap to zero.
                    vitals::Metrics::account_poll_error();
                    tracing::warn!(%error, "trade: clearinghouseState poll failed");
                    continue;
                }
            };
            Self::publish_margin(&state, &guard);
            for instrument in universe.instruments() {
                let szi = state
                    .positions()
                    .iter()
                    .find(|p| p.coin() == instrument.coin())
                    .map_or(0.0, hyperliquid::AccountPosition::szi);
                vitals::Metrics::engine_inventory(instrument.coin(), szi);
                if let Ok(mut tx) = feedback.lock() {
                    let _ = tx.push(EngineFeedback::Assign(instrument.asset(), SignedQty::from_f64(szi)));
                }
            }
        }
    }

    /// Account and per-position gauges, plus the account-global liquidation posture. The posture
    /// is observability only for now: a non-Normal posture is logged loudly.
    fn publish_margin(state: &AccountState, guard: &MarginGuard) {
        vitals::Metrics::account_value(state.account_value());
        vitals::Metrics::withdrawable(state.withdrawable());
        vitals::Metrics::maintenance_margin(state.maintenance_margin());
        vitals::Metrics::margin_ratio(state.margin_ratio());
        vitals::Metrics::effective_leverage(state.effective_leverage());
        let margin = AccountMargin::new(state.account_value(), state.maintenance_margin());
        let posture = guard.assess(margin);
        vitals::Metrics::margin_posture(posture.severity());
        if posture != Posture::Normal {
            tracing::warn!(
                ?posture,
                ratio = margin.ratio(),
                account_value = state.account_value(),
                maintenance = state.maintenance_margin(),
                "trade: margin guard escalated — approaching liquidation"
            );
        }
        for p in state.positions() {
            vitals::Metrics::position(p.coin(), p.szi());
            vitals::Metrics::unrealized_pnl(p.coin(), p.unrealized_pnl());
            vitals::Metrics::position_notional(p.coin(), p.position_value());
            if let Some(liq) = p.liquidation_px() {
                vitals::Metrics::liquidation_px(p.coin(), liq);
            }
            if let Some(d) = p.liquidation_distance() {
                vitals::Metrics::liquidation_distance(p.coin(), d);
            }
        }
    }

    /// Venue-derived P&L, polled from `userFills` so it survives restarts. Cumulative within the
    /// venue's most-recent-2000-fills window.
    async fn poll_fills(session: Session, user: String) {
        let info = session.info();
        let mut tick = tokio::time::interval(Duration::from_secs(15));
        loop {
            tick.tick().await;
            match info.fill_totals(&user).await {
                Ok(totals) => {
                    vitals::Metrics::realized_pnl(totals.realized_pnl());
                    vitals::Metrics::fees(totals.fees());
                    vitals::Metrics::traded_volume(totals.notional());
                }
                Err(error) => {
                    vitals::Metrics::account_poll_error();
                    tracing::warn!(%error, "trade: userFills poll failed");
                }
            }
        }
    }

    /// Read path: market data plus our own order/fill loopback, onto the ingress ring.
    fn spawn_reader(&self, mut ingress_tx: IngressTx) {
        let universe = self.universe().clone();
        let account = self.account().to_owned();
        let network = self.session().network();
        tokio::spawn(async move {
            let coins = universe.coins();
            let resolve = move |coin: &str| universe.resolve(coin);
            hyperliquid::Reader::new(resolve, MonoClock::new(), SystemWall, move |event| {
                Self::log_event(&event);
                let _ = ingress_tx.push(event);
            })
            .with_user(account)
            .run(network.ws_url(), &coins)
            .await;
        });
    }

    /// The engine thread: fold the pipeline and push plans onto egress, parking briefly when idle.
    fn spawn_engine(
        mut spinner: Spinner<MicroPricer, MonoClock>,
        mut ingress_rx: IngressRx,
        mut feedback_rx: FeedbackRx,
        mut egress_tx: EgressTx,
    ) {
        std::thread::spawn(move || {
            loop {
                if spinner.tick(&mut ingress_rx, &mut feedback_rx, &mut egress_tx) == 0 {
                    std::thread::sleep(Duration::from_micros(200));
                }
            }
        });
    }

    /// The one task that owns `Execution`, the single signer and nonce cursor: it drains egress
    /// (orders) and re-arms the `scheduleCancel` dead-man's switch, so a dead process's orders lapse.
    fn spawn_control_plane(&self, mut execution: Execution<SystemWall>, mut egress_rx: EgressRx) {
        let mut dead_man = DeadMansSwitch::new(self.config().dead_man_lead_ms());
        let refresh_period = self.config().dead_man_refresh();
        let dead_man_enabled = self.config().dead_man_enabled();
        tokio::spawn(async move {
            let mut refresh = tokio::time::interval(refresh_period);
            let mut poll = tokio::time::interval(Duration::from_millis(1));
            loop {
                tokio::select! {
                    _ = refresh.tick() => {
                        if dead_man_enabled
                            && let Some(action) = dead_man.refresh(SystemWall.now_unix_ms())
                        {
                            let _ = execution
                                .arm(action)
                                .inspect_err(|error| tracing::warn!(%error, "dead-man's switch"));
                        }
                    }
                    _ = poll.tick() => egress_rx.by_ref().for_each(|plan| {
                        if !plan.is_empty() {
                            tracing::debug!(actions = plan.actions().len(), "submitting order plan");
                        }
                        let _ = execution
                            .submit(&plan)
                            .inspect_err(|error| tracing::warn!(%error, "execution submit"));
                    }),
                }
            }
        });
    }

    /// Cancel every order the account has resting and return the count, so the bot never stacks a
    /// ladder on orphans (at startup) or leaves any behind (at shutdown).
    async fn cancel_all_resting(&self) -> Result<usize, AppError> {
        let network = self.session().network();
        let orders = self.session().info().open_orders(self.account()).await?;
        if orders.is_empty() {
            return Ok(0);
        }
        let cancels = orders
            .iter()
            .filter_map(|o| self.universe().resolve(o.coin()).map(|a| (a.index(), o.oid())))
            .collect::<Vec<(u32, u64)>>();
        let wallet = AgentWallet::from_hex(self.agent_key(), network)?;
        let nonce = SystemWall.now_unix_ms().millis();
        wallet.cancel_orders(&cancels, nonce).await?;
        Ok(cancels.len())
    }

    /// One `updateLeverage` per coin, clamped to the coin's venue `maxLeverage` (floored at 1). Sent
    /// before `Execution` runs, so nonces are `base_ms + i` to stay strictly increasing.
    async fn set_leverage(&self, cross: bool, leverage: u32) -> Result<(), AppError> {
        let network = self.session().network();
        let wallet = AgentWallet::from_hex(self.agent_key(), network)?;
        let base = SystemWall.now_unix_ms().millis();
        for (nonce, instrument) in (base..).zip(self.universe().instruments()) {
            let lev = leverage.clamp(1, u32::from(instrument.max_leverage()));
            let asset = instrument.asset().index();
            let response = wallet.update_leverage(asset, cross, lev, nonce).await?;
            tracing::debug!(coin = instrument.coin(), lev, cross, %response, "set leverage");
        }
        Ok(())
    }

    /// Log inbound events in the reader task, never the spin loop: own fills at `info`, own order
    /// updates at `debug`, raw market data at `trace`.
    fn log_event(event: &MarketEvent) {
        match event {
            MarketEvent::OwnFill {
                asset,
                side,
                price,
                qty,
                fee,
                ..
            } => {
                let (px, q) = (price.as_f64(), qty.as_f64());
                vitals::Metrics::fill(if side.is_buy() { "bid" } else { "ask" }, px * q);
                vitals::Metrics::fee_paid(fee.as_f64());
                // lint:allow(happy-path-log) the audit trail of live fills on real money
                tracing::info!(asset = asset.index(), ?side, px, qty = q, fee = fee.as_f64(), "fill");
            }
            MarketEvent::OwnOrderUpdate { asset, cloid, oid, .. } => {
                tracing::debug!(asset = asset.index(), ?cloid, ?oid, "own order update");
            }
            MarketEvent::Bbo { asset, .. } => tracing::trace!(asset = asset.index(), "bbo"),
            MarketEvent::L2Snapshot { asset, .. } => {
                tracing::trace!(asset = asset.index(), "l2 snapshot");
            }
            MarketEvent::Trade { .. } => tracing::trace!("trade print"),
            MarketEvent::FundingCtx { asset, .. } => {
                tracing::trace!(asset = asset.index(), "funding ctx");
            }
        }
    }

    const fn account(&self) -> &str {
        self.account.as_str()
    }

    const fn agent_key(&self) -> &str {
        self.agent_key.as_str()
    }

    const fn config(&self) -> &TradeConfig {
        &self.config
    }

    const fn session(&self) -> Session {
        self.session
    }

    const fn universe(&self) -> &Universe {
        &self.universe
    }
}
