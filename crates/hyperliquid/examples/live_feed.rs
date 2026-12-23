//! Live smoke of the public Hyperliquid WS (read-only): ten seconds of the BTC feed must carry
//! events. It needs the network, so no suite runs it: `cargo run -p hyperliquid --example live_feed`.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use base::{AssetId, ManualClock, WallClock, WallMs};
use hyperliquid::Reader;

/// A fixed wall clock, and the one coin the feed resolves.
struct Edge;

impl WallClock for Edge {
    fn now_unix_ms(&self) -> WallMs {
        WallMs::new(0)
    }
}

impl Edge {
    fn resolve(coin: &str) -> Option<AssetId> {
        (coin == "BTC").then(|| AssetId::new(0))
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let count = Arc::new(AtomicUsize::new(0));
    let seen = count.clone();
    let mut reader = Reader::new(Edge::resolve, ManualClock::new(0), Edge, move |_| {
        seen.fetch_add(1, Relaxed);
    });
    let _ =
        tokio::time::timeout(Duration::from_secs(10), reader.run("wss://api.hyperliquid.xyz/ws", &["BTC".to_string()]))
            .await;
    let n = count.load(Relaxed);
    assert!(n > 0, "expected >0 events from the live BTC feed in 10s, got {n}");
}
