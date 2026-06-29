//! The `trade` subcommand: the live loop (the WP-8 entry point, ADR-0001).
//!
//! Composes the hybrid runtime end-to-end —
//! `Reader → ingress ring → Spinner (engine) → egress ring → Execution → ActionSender → venue` —
//! and runs the reference `MicroPricer` over it. **It places real orders**, so it is gated:
//! it does nothing without `$NAVIER_AGENT_KEY` (the approved agent key) and `$NAVIER_ACCOUNT_ADDRESS`
//! (the account whose fills/orders we watch), defaults to testnet, and the agent key never appears
//! on the CLI. The control-plane task that drains the egress ring also refreshes the `scheduleCancel`
//! dead-man's switch (HYPERLIQUID §10) — both signed through the **one** `Execution` (a single agent
//! nonce cursor), so a dead process leaves no unmanaged orders. The pinned/isolated busy-spin thread
//! is the Sleep/park fallback here (RUNTIME).
//!
//! All parameters — universe, quote ladder, budget, risk limits, OMS band, dead-man timing — come
//! from `config/trade.toml` ([`TradeConfig`], override with `--config <path>`); signal/substrate
//! params from `config/calibration.toml` (else the SIGNALS §10 priors).

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use base::{AssetId, SignedQty, StrategyId, WallClock};
use engine::{Pipeline, Spinner, egress, feedback, ingress};
use hyperliquid::{ActionSender, AgentWallet, DeadMansSwitch, Execution, Network};
use risk::{AccountMargin, MarginGuard, Posture};
use signal::SubstrateConfig;
use strategy::MicroPricer;
use venue::{EngineFeedback, ExecutionSink, MarketEvent};

use crate::calibration::Calibration;
use crate::clock::{MonoClock, SystemWall};
use crate::session::{metrics_addr, network_universe, take_network};
use crate::trade_config::TradeConfig;

/// `navier trade [testnet|mainnet] [--config <path>]` — run the live MM loop (defaults to
/// testnet; mainnet is opt-in). Agent key + account address from env; tunables from the config.
pub(crate) async fn run(args: Vec<String>) -> Result<()> {
    let (network, args) = take_network(args);
    let agent_key = std::env::var("NAVIER_AGENT_KEY").context(
        "set NAVIER_AGENT_KEY to the approved agent private key (`navier agent --submit`)",
    )?;
    let account = std::env::var("NAVIER_ACCOUNT_ADDRESS")
        .context("set NAVIER_ACCOUNT_ADDRESS to the account whose orders/fills to watch")?;

    let config_path = args
        .iter()
        .position(|a| a == "--config")
        .and_then(|i| args.get(i + 1))
        .map_or("config/trade.toml", String::as_str);
    let config = TradeConfig::load(config_path)?;

    let universe = network_universe(network, config.coins()).await?;
    let assets: Vec<AssetId> = universe.instruments().iter().map(|i| i.asset()).collect();

    // Clean slate: cancel anything resting from a prior crashed/killed run so we never stack a new
    // ladder on top of orphans (the OMS starts with an empty believed book).
    match cancel_all_resting(network, &account, &agent_key, &universe).await {
        Ok(0) => {}
        Ok(n) => tracing::warn!(n, "startup: cancelled pre-existing resting orders"),
        Err(error) => tracing::warn!(%error, "startup cancel failed (continuing)"),
    }
    let shutdown_account = account.clone();

    // Set per-asset leverage / margin mode before quoting, if the `[margin]` section is present.
    // Each coin is clamped to its venue maxLeverage so an over-set value can't be rejected. This
    // only sets margin/liquidation headroom — position size is governed by the risk/budget caps.
    if let Some((cross, leverage)) = config.margin() {
        match set_leverage(network, &agent_key, &universe, cross, leverage).await {
            Ok(()) => tracing::warn!(cross, leverage, "startup: set per-asset leverage"),
            Err(error) => tracing::warn!(%error, "startup set-leverage failed (continuing)"),
        }
    }

    // Signal/substrate params from the calibration artifact if present, else the §10 priors.
    let calibration_path = "config/calibration.toml";
    let substrate = if Path::new(calibration_path).exists() {
        Calibration::load(calibration_path)?.to_substrate_config(&universe)
    } else {
        tracing::info!(
            calibration_path,
            "no calibration file; using SIGNALS §10 default priors"
        );
        SubstrateConfig::default()
    };

    // The seams: ingress ring (reader → engine), egress ring (engine → control plane), the feedback
    // ring (control plane → engine: venue rejections → OMS reconcile, OMS §6), and the
    // Execution → ActionSender channel (signed requests → wire).
    let (mut ingress_tx, mut ingress_rx) = ingress(8192);
    let (mut egress_tx, mut egress_rx) = egress(1024);
    let (feedback_tx, mut feedback_rx) = feedback(1024);
    // Two control-plane producers share the single-producer feedback ring behind a mutex (control
    // plane, never the hot path): the action sender's reject callback and the inventory poll.
    let feedback_tx = Arc::new(Mutex::new(feedback_tx));
    let (action_tx, action_rx) = tokio::sync::mpsc::channel(256);

    let wallet = AgentWallet::from_hex(&agent_key, network)?;
    let mut execution = Execution::new(wallet, SystemWall, action_tx);
    // On a venue rejection the sender loops the refused cloid onto the feedback ring; the engine
    // drains it into the OMS so the rung re-places instead of staying believed-resting forever.
    let reject_feedback = Arc::clone(&feedback_tx);
    let mut sender = ActionSender::new(action_rx, network, move |cloid| {
        if let Ok(mut tx) = reject_feedback.lock() {
            let _ = tx.push(EngineFeedback::Reject(cloid));
        }
    });

    let maker = MicroPricer::new(StrategyId::new(1), assets, config.mm_params());
    // Seed the OMS cloid cursor from the wall clock (×1e6 headroom) so this session's cloids never
    // collide with a prior session's still-resting orders or recent fills (HL cloids must be unique).
    let mut oms = config.oms();
    oms.seed_cloids(SystemWall.now_unix_ms().millis() as u128 * 1_000_000);
    let pipeline = Pipeline::with_config(
        vec![maker],
        config.budget(),
        config.limits(),
        oms,
        substrate,
    );
    let mut spinner = Spinner::new(pipeline, MonoClock::new());

    tracing::warn!(?network, %account, config = config_path, "trade: LIVE — connecting and placing orders");

    // Observability: serve the Prometheus `/metrics` endpoint and poll the account's authoritative
    // position / uPnL / value into gauges every few seconds (control plane — never the hot path).
    // Feeds the "navier — Trading" Grafana dashboard (docs/OBSERVABILITY.md).
    vitals::serve(metrics_addr());
    {
        let user = account.clone();
        let info_url = format!("{}/info", network.rest_url());
        // The poll is inventory's source of truth: every cycle it pushes each managed instrument's
        // authoritative `szi` onto the feedback ring (0 for any not currently held, so a flatten is
        // reflected), seeding the engine at startup and correcting drift across reconnects
        // (MM_SKEW_HANDOFF Feature A).
        let poll_universe = universe.clone();
        let poll_feedback = Arc::clone(&feedback_tx);
        // Account-global liquidation guard (RISK §3.3): each poll, map the venue's margin summary
        // to a posture. Observability now (posture isn't yet consumed by the live quoting loop —
        // wiring it into the engine is the follow-up); a non-Normal posture is logged loudly.
        let margin_guard: MarginGuard = MarginGuard::default();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(3));
            loop {
                tick.tick().await;
                let state = match hyperliquid::account_state(&info_url, &user).await {
                    Ok(state) => state,
                    Err(error) => {
                        // Account gauges go stale on a failed poll; a run of these is what makes
                        // uPnL/value snap to zero on the dashboard. Make it observable, then retry.
                        vitals::metrics::account_poll_error();
                        tracing::warn!(%error, "trade: clearinghouseState poll failed");
                        continue;
                    }
                };
                vitals::metrics::account_value(state.account_value());
                vitals::metrics::withdrawable(state.withdrawable());
                vitals::metrics::maintenance_margin(state.maintenance_margin());
                vitals::metrics::margin_ratio(state.margin_ratio());
                vitals::metrics::effective_leverage(state.effective_leverage());
                let margin = AccountMargin::new(state.account_value(), state.maintenance_margin());
                let posture = margin_guard.assess(margin);
                vitals::metrics::margin_posture(posture.severity());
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
                    vitals::metrics::position(p.coin(), p.szi());
                    vitals::metrics::unrealized_pnl(p.coin(), p.unrealized_pnl());
                    vitals::metrics::position_notional(p.coin(), p.position_value());
                    if let Some(liq) = p.liquidation_px() {
                        vitals::metrics::liquidation_px(p.coin(), liq);
                    }
                    if let Some(d) = p.liquidation_distance() {
                        vitals::metrics::liquidation_distance(p.coin(), d);
                    }
                }
                for instrument in poll_universe.instruments() {
                    let szi = state
                        .positions()
                        .iter()
                        .find(|p| p.coin() == instrument.coin())
                        .map_or(0.0, |p| p.szi());
                    vitals::metrics::engine_inventory(instrument.coin(), szi);
                    let position = SignedQty::from_mantissa((szi * 1e8) as i64);
                    if let Ok(mut tx) = poll_feedback.lock() {
                        let _ = tx.push(EngineFeedback::Assign(instrument.asset(), position));
                    }
                }
            }
        });
    }

    // Venue-derived P&L poll (slower — userFills is a heavier query). Sums realized PnL, fees, and
    // traded volume from the venue each cycle, so the figures are restart-proof (a process-local
    // counter would zero on restart). Cumulative within the venue's most-recent-2000-fills window.
    {
        let user = account.clone();
        let info_url = format!("{}/info", network.rest_url());
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(15));
            loop {
                tick.tick().await;
                match hyperliquid::fill_totals(&info_url, &user).await {
                    Ok(totals) => {
                        vitals::metrics::realized_pnl(totals.realized_pnl());
                        vitals::metrics::fees(totals.fees());
                        vitals::metrics::traded_volume(totals.notional());
                    }
                    Err(error) => {
                        vitals::metrics::account_poll_error();
                        tracing::warn!(%error, "trade: userFills poll failed");
                    }
                }
            }
        });
    }

    // Read path: WS reader (market data + our own order/fill loopback) → ingress ring.
    let reader_universe = universe.clone();
    tokio::spawn(async move {
        let coins = reader_universe.coins();
        let resolve = move |coin: &str| reader_universe.resolve(coin);
        hyperliquid::Reader::new(resolve, MonoClock::new(), SystemWall, move |event| {
            log_event(&event);
            let _ = ingress_tx.push(event);
        })
        .with_user(account)
        .run(network.ws_url(), &coins)
        .await;
    });

    // Engine: the busy-spin thread folds the pipeline and pushes plans onto egress (Sleep/park
    // fallback wait strategy on a non-isolated core — the pinned/isolated path lands in deployment).
    std::thread::spawn(move || {
        loop {
            if spinner.tick(&mut ingress_rx, &mut feedback_rx, &mut egress_tx) == 0 {
                std::thread::sleep(Duration::from_micros(200));
            }
        }
    });

    // Control plane: ONE task owns Execution — the single signer/nonce. It both drains the egress
    // ring (orders) and refreshes the scheduleCancel dead-man's switch on a timer (HYPERLIQUID §10);
    // both sign through the same nonce cursor. If this process dies, the venue cancels every resting
    // order ~lead later, exposure bounded regardless of process health.
    let mut dead_man = DeadMansSwitch::new(config.dead_man_lead_ms());
    let refresh_period = config.dead_man_refresh();
    let dead_man_enabled = config.dead_man_enabled();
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
                        tracing::debug!(actions = plan.actions.len(), "submitting order plan");
                    }
                    let _ = execution
                        .submit(&plan)
                        .inspect_err(|error| tracing::warn!(%error, "execution submit"));
                }),
            }
        }
    });

    // Transport: drain the signed-request channel and send over WS post / REST. Runs until Ctrl-C;
    // on shutdown, cancel every resting order so a killed process leaves no orphans (the dead-man's
    // switch is volume-gated and off on a fresh account). After the sender stops no new orders ship.
    tokio::select! {
        result = sender.run() => result.map_err(anyhow::Error::from),
        _ = tokio::signal::ctrl_c() => {
            tracing::warn!("shutdown: cancelling resting orders");
            match cancel_all_resting(network, &shutdown_account, &agent_key, &universe).await {
                Ok(n) => tracing::warn!(n, "shutdown: cancelled resting orders; exiting"),
                Err(error) => tracing::error!(%error, "shutdown cancel failed"),
            }
            Ok(())
        }
    }
}

/// Cancel every order the account has resting (`openOrders` → cancel by `(asset, oid)`). Clears the
/// book on startup (orphans from a prior crash/kill) and on graceful shutdown, so the bot never
/// stacks a ladder on stale orders. Resolves coins through `universe`; returns the count cancelled.
async fn cancel_all_resting(
    network: Network,
    account: &str,
    agent_key: &str,
    universe: &base::Universe,
) -> Result<usize> {
    let info_url = format!("{}/info", network.rest_url());
    let orders = hyperliquid::open_orders(&info_url, account).await?;
    if orders.is_empty() {
        return Ok(0);
    }
    let cancels: Vec<(u32, u64)> = orders
        .iter()
        .filter_map(|o| universe.resolve(o.coin()).map(|a| (a.index(), o.oid())))
        .collect();
    let wallet = AgentWallet::from_hex(agent_key, network)?;
    let nonce = SystemWall.now_unix_ms().millis();
    hyperliquid::cancel_orders(&wallet, network, &cancels, nonce).await?;
    Ok(cancels.len())
}

/// Set every quoted asset's leverage / margin mode via one `updateLeverage` per coin, each clamped
/// to that asset's venue `maxLeverage` (floored at 1). Sent over REST before quoting, so the live
/// `Execution` nonce cursor is not yet running; nonces are `base_ms + i` to stay strictly
/// increasing across the batch.
async fn set_leverage(
    network: Network,
    agent_key: &str,
    universe: &base::Universe,
    cross: bool,
    leverage: u32,
) -> Result<()> {
    let wallet = AgentWallet::from_hex(agent_key, network)?;
    let base = SystemWall.now_unix_ms().millis();
    for (i, instrument) in universe.instruments().iter().enumerate() {
        let lev = leverage.clamp(1, instrument.max_leverage() as u32);
        let response = hyperliquid::update_leverage(
            &wallet,
            network,
            instrument.asset().index(),
            cross,
            lev,
            base + i as u64,
        )
        .await?;
        tracing::info!(coin = instrument.coin(), lev, cross, %response, "set leverage");
    }
    Ok(())
}

/// Log inbound events at the control-plane edge (the reader task — **never** the spin loop): our
/// own fills at `info`, our own order-state changes at `debug`, raw market data at `trace`. Tune
/// with `RUST_LOG` — `info` for fills + lifecycle (default), `debug` to add quoting, `trace` for
/// the full feed.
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
            vitals::metrics::fill(if side.is_buy() { "bid" } else { "ask" }, px * q);
            vitals::metrics::fee_paid(fee.as_f64());
            tracing::info!(
                asset = asset.index(),
                ?side,
                px,
                qty = q,
                fee = fee.as_f64(),
                "fill"
            )
        }
        MarketEvent::OwnOrderUpdate {
            asset, cloid, oid, ..
        } => tracing::debug!(asset = asset.index(), ?cloid, ?oid, "own order update"),
        MarketEvent::Bbo { asset, .. } => tracing::trace!(asset = asset.index(), "bbo"),
        MarketEvent::L2Snapshot { asset, .. } => {
            tracing::trace!(asset = asset.index(), "l2 snapshot")
        }
        MarketEvent::Trade { .. } => tracing::trace!("trade print"),
        MarketEvent::FundingCtx { asset, .. } => {
            tracing::trace!(asset = asset.index(), "funding ctx")
        }
    }
}
