use std::time::Duration;

use base::{AssetId, ManualClock, MonoInstant, Side, WallClock, WallMs};
use tokio_tungstenite::tungstenite::Message;
use venue::MarketEvent;

use crate::{Reader, handle_message};

struct FixedWall(u64);
impl WallClock for FixedWall {
    fn now_unix_ms(&self) -> WallMs {
        WallMs::new(self.0)
    }
}

fn resolver(coin: &str) -> Option<AssetId> {
    match coin {
        "BTC" => Some(AssetId::new(0)),
        "SOL" => Some(AssetId::new(2)),
        _ => None,
    }
}

#[test]
fn handle_message_pushes_normalized_events() {
    let mut out = Vec::new();
    let trades = r#"{"channel":"trades","data":[
            {"coin":"SOL","side":"B","px":"142.1","sz":"3.0","time":1,"hash":"0x01","tid":11,"users":["0xa","0xb"]},
            {"coin":"SOL","side":"A","px":"142.0","sz":"1.0","time":2,"hash":"0x02","tid":12,"users":["0xc","0xd"]}]}"#;
    handle_message(
        trades,
        &resolver,
        MonoInstant::new(7),
        WallMs::new(9),
        &mut |e| out.push(e),
    )
    .unwrap();
    assert_eq!(out.len(), 2);
    assert!(matches!(out[0], MarketEvent::Trade { trade, .. } if trade.aggressor == Side::Bid));
}

#[test]
fn handle_message_drops_unknown_coins() {
    let mut out = Vec::new();
    let bbo = r#"{"channel":"bbo","data":{"coin":"DOGE","time":1,"bbo":[{"px":"1.0","sz":"1.0","n":1},null]}}"#;
    handle_message(
        bbo,
        &resolver,
        MonoInstant::new(0),
        WallMs::new(0),
        &mut |e| out.push(e),
    )
    .unwrap();
    assert!(out.is_empty());
}

#[tokio::test]
async fn pump_drains_a_stream_and_skips_garbage() {
    let frames = vec![
        Ok(Message::Text(
            r#"{"channel":"bbo","data":{"coin":"BTC","time":1,"bbo":[{"px":"104250.0","sz":"1.5","n":3},null]}}"#
                .to_string(),
        )),
        Ok(Message::Text("not json".to_string())),
        Ok(Message::Ping(Vec::new())),
    ];
    let mut out = Vec::new();
    Reader::new(resolver, ManualClock::new(0), FixedWall(0), |e| out.push(e))
        .pump(futures_util::stream::iter(frames))
        .await
        .unwrap();
    assert_eq!(out.len(), 1);
    assert!(matches!(out[0], MarketEvent::Bbo { .. }));
}

// Hits the live Hyperliquid WS (read-only public data). Excluded from the normal
// suite; run explicitly: `cargo test -p hyperliquid -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "live network: connects to wss://api.hyperliquid.xyz"]
async fn smoke_live_btc_feed() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    let count = Arc::new(AtomicUsize::new(0));
    let seen = count.clone();
    let mut reader = Reader::new(resolver, ManualClock::new(0), FixedWall(0), move |_| {
        seen.fetch_add(1, Relaxed);
    });
    let _ = tokio::time::timeout(
        Duration::from_secs(10),
        reader.run("wss://api.hyperliquid.xyz/ws", &["BTC".to_string()]),
    )
    .await;
    let n = count.load(Relaxed);
    println!("smoke: received {n} normalized BTC events in 10s");
    assert!(n > 0, "expected >0 events from the live BTC feed");
}
