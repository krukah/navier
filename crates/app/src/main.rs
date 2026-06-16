//! `app` — composition root and binaries.
//!
//! Injects a concrete `venue` implementation into the engine and owns config, CLI, and
//! process lifecycle. The **only** crate that depends on `hyperliquid` (ADR-0001).
//!
//! Phase-1 binary: `navier tape` wires the live read→ring→engine pipeline and streams our
//! reconstructed BTC top-of-book to the terminal. Subsequent phases add `record`/`replay`
//! and the pinned engine thread; this is the composition those hang off.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use base::{AssetId, Clock, MonoInstant, WallClock, WallMs};
use engine::{Engine, ingress};

const HL_WS: &str = "wss://api.hyperliquid.xyz/ws";

/// Monotonic edge clock for stamping ingress events (Phase-1; the pinned engine's TSC
/// clock replaces it later — RUNTIME §3).
#[derive(Clone, Copy)]
struct MonoClock {
    start: Instant,
}

impl Clock for MonoClock {
    fn now_mono(&self) -> MonoInstant {
        MonoInstant(self.start.elapsed().as_nanos() as u64)
    }
}

/// Wall-clock edge source (Unix ms), used only at the edge per CONVENTIONS §3.
#[derive(Clone, Copy)]
struct SystemWall;

impl WallClock for SystemWall {
    fn now_unix_ms(&self) -> WallMs {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64);
        WallMs(ms.unwrap_or(0))
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("tape") => tape(std::env::args().nth(2).and_then(|s| s.parse().ok())).await,
        _ => {
            eprintln!(
                "navier {} — usage: navier tape [secs]   (live BTC tape via the read→ring→engine pipeline)",
                env!("CARGO_PKG_VERSION")
            );
            Ok(())
        }
    }
}

/// Run the full pipeline against the live HL feed and print our reconstructed BTC top-of-
/// book whenever it changes. The WS reader (control plane) pushes onto the ingress ring;
/// this task drains it through the engine and renders.
async fn tape(secs: Option<u64>) -> Result<()> {
    let (mut tx, mut rx) = ingress(8192);
    let btc = AssetId::new(0);
    let deadline = secs.map(|s| Instant::now() + Duration::from_secs(s));
    let clock = MonoClock {
        start: Instant::now(),
    };
    // WS reader on the control plane: its sink pushes normalized events onto the ring.
    tokio::spawn(async move {
        let resolve = |coin: &str| (coin == "BTC").then(|| AssetId::new(0));
        hyperliquid::run(
            HL_WS.to_string(),
            vec!["BTC".to_string()],
            resolve,
            clock,
            SystemWall,
            move |event| {
                let _ = tx.push(event);
            },
        )
        .await;
    });
    println!("connecting to {HL_WS} … Ctrl-C to stop");
    let mut engine = Engine::new();
    let mut last = None;
    loop {
        engine.drain(&mut rx);
        if let Some((bid, ask)) = engine
            .book(btc)
            .and_then(|b| b.best_bid().zip(b.best_ask()))
        {
            // Dedupe on exact mantissas; render from f64.
            let key = (bid.price().mantissa(), ask.price().mantissa());
            if Some(key) != last {
                last = Some(key);
                let (b, a) = (bid.price().as_f64(), ask.price().as_f64());
                println!(
                    "BTC  bid {b:>10.1} x{:<8.4}  ask {a:>10.1} x{:<8.4}  mid {:>10.2}  spread {:>5.2}  | {} evts",
                    bid.qty().as_f64(),
                    ask.qty().as_f64(),
                    (b + a) / 2.0,
                    a - b,
                    engine.applied(),
                );
            }
        }
        if deadline.is_some_and(|d| Instant::now() >= d) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
