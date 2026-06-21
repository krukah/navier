//! The `trade` subcommand: the live loop (the WP-8 entry point, ADR-0001).
//!
//! Composes the hybrid runtime end-to-end —
//! `Reader → ingress ring → Spinner (engine) → egress ring → Execution → ActionSender → venue` —
//! and runs the reference `MicropriceMaker` over it. **It places real orders**, so it is gated:
//! it does nothing without `$NAVIER_AGENT_KEY` (the approved agent key) and `$NAVIER_ACCOUNT_ADDRESS`
//! (the account whose fills/orders we watch), defaults to testnet, and the agent key never appears
//! on the CLI. The `scheduleCancel` dead-man's switch shares the agent's nonce cursor with
//! `Execution`, so it is wired through one signing authority in a follow-up; this cut is the order
//! path. The pinned/isolated busy-spin thread is the Sleep/park fallback here (RUNTIME).

use std::time::Duration;

use anyhow::{Context, Result};
use base::{AssetId, Pxx, Qty, StrategyId};
use engine::{Pipeline, Spinner, egress, ingress};
use hyperliquid::{ActionSender, AgentWallet, Execution, Network};
use oms::Oms;
use risk::Limits;
use strategy::{Budget, MicropriceMaker, MmParams};
use venue::ExecutionSink;

use crate::clock::{MonoClock, SystemWall};
use crate::session::network_universe;

fn px(v: f64) -> Pxx {
    Pxx::from_mantissa((v * 1e8) as i64)
}

fn qty(v: f64) -> Qty {
    Qty::from_mantissa((v * 1e8) as i64)
}

fn usd(v: f64) -> base::Notional {
    base::Notional::of(px(v), qty(1.0))
}

/// `navier trade [testnet|mainnet]` — run the live MM loop. Agent key + account address from env.
pub(crate) async fn run(args: Vec<String>) -> Result<()> {
    let network = match args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(String::as_str)
    {
        Some("mainnet") => Network::Mainnet,
        Some("testnet") | None => Network::Testnet,
        Some(other) => anyhow::bail!("unknown network {other:?} — expected testnet|mainnet"),
    };
    let agent_key = std::env::var("NAVIER_AGENT_KEY").context(
        "set NAVIER_AGENT_KEY to the approved agent private key (`navier agent --submit`)",
    )?;
    let account = std::env::var("NAVIER_ACCOUNT_ADDRESS")
        .context("set NAVIER_ACCOUNT_ADDRESS to the account whose orders/fills to watch")?;

    let universe = network_universe(network).await?;
    let assets: Vec<AssetId> = universe.instruments().iter().map(|i| i.asset()).collect();

    // The three seams: ingress ring (reader → engine), egress ring (engine → control plane), and
    // the Execution → ActionSender channel (signed requests → wire).
    let (mut ingress_tx, mut ingress_rx) = ingress(8192);
    let (mut egress_tx, mut egress_rx) = egress(1024);
    let (action_tx, action_rx) = tokio::sync::mpsc::channel(256);

    let wallet = AgentWallet::from_hex(&agent_key, network)?;
    let mut execution = Execution::new(wallet, SystemWall, action_tx);
    let mut sender = ActionSender::new(action_rx, network);

    let params = MmParams::new(px(0.5), px(0.5), 3, qty(0.01));
    let maker = MicropriceMaker::new(StrategyId::new(1), assets, params);
    let pipeline = Pipeline::new(
        vec![maker],
        Budget::new(8, usd(1_000_000.0)),
        Limits::new(500, qty(100.0), usd(1_000_000.0), qty(100.0)),
        Oms::new(px(0.01), qty(0.001)),
    );
    let mut spinner = Spinner::new(pipeline, MonoClock::new());

    tracing::warn!(?network, %account, "trade: LIVE — connecting and placing orders");

    // Read path: WS reader (market data + our own order/fill loopback) → ingress ring.
    let reader_universe = universe.clone();
    tokio::spawn(async move {
        let coins = reader_universe.coins();
        let resolve = move |coin: &str| reader_universe.resolve(coin);
        hyperliquid::Reader::new(resolve, MonoClock::new(), SystemWall, move |event| {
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
            if spinner.tick(&mut ingress_rx, &mut egress_tx) == 0 {
                std::thread::sleep(Duration::from_micros(200));
            }
        }
    });

    // Control plane: drain the egress ring and sign+enqueue each plan (Execution is sync; the wire
    // send is the ActionSender's async job).
    tokio::spawn(async move {
        loop {
            // Drain the whole available batch, then yield — one ring poll per idle wait.
            egress_rx.by_ref().for_each(|plan| {
                let _ = execution
                    .submit(&plan)
                    .inspect_err(|error| tracing::warn!(%error, "execution submit"));
            });
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    });

    // Transport: drain the signed-request channel and send over WS post / REST. Runs until the
    // channel closes; keeps the process alive.
    sender.run().await.map_err(anyhow::Error::from)
}
