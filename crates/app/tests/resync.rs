//! Forced-disconnect resync (Gate 1 #2, HYPERLIQUID §9).
//!
//! HL warns disconnects arrive unannounced; `l2Book` resends a full `isSnapshot` on every
//! message, so the book reseeds itself on reconnect (HYPERLIQUID §9 step 2). This spans the
//! real data plane — `hyperliquid`'s WS `Reader`/normalization feeding `engine`'s book
//! reconstruction — and asserts that a stream dropped mid-session, leaving the book
//! degraded, recovers cleanly from the next snapshot with no stale level surviving the gap.
//!
//! `app` is the only crate that may name both `hyperliquid` and `engine`, so the
//! cross-plane test lives here.

use base::{AssetId, ManualClock, WallClock, WallMs};
use engine::Engine;
use hyperliquid::Reader;
use tokio_tungstenite::tungstenite::Message;
use venue::MarketEvent;

const BTC: AssetId = AssetId::new(0);

// A two-sided seed, then a one-sided BBO (ask absent) — the degraded last state the engine
// holds as the link drops: no fair value, so risk must halt quoting (HYPERLIQUID §9 step 4).
const SNAP_PRE: &str = r#"{"channel":"l2Book","data":{"coin":"BTC","time":1700000000000,
    "levels":[[{"px":"104250.0","sz":"1.5","n":3},{"px":"104249.0","sz":"4.0","n":2}],
              [{"px":"104251.0","sz":"2.0","n":1},{"px":"104252.0","sz":"1.0","n":1}]]}}"#;
const BBO_ONE_SIDED: &str = r#"{"channel":"bbo","data":{"coin":"BTC","time":1700000000001,
    "bbo":[{"px":"104250.5","sz":"1.0","n":1},null]}}"#;

// The reconnect's first `isSnapshot`, at a market that moved during the gap.
const SNAP_POST: &str = r#"{"channel":"l2Book","data":{"coin":"BTC","time":1700000000500,
    "levels":[[{"px":"105000.0","sz":"2.0","n":2},{"px":"104999.0","sz":"3.0","n":1}],
              [{"px":"105001.0","sz":"1.0","n":1},{"px":"105002.0","sz":"4.0","n":2}]]}}"#;

struct FixedWall;

impl WallClock for FixedWall {
    fn now_unix_ms(&self) -> WallMs {
        WallMs::new(0)
    }
}

fn btc(coin: &str) -> Option<AssetId> {
    (coin == "BTC").then_some(BTC)
}

/// One WS session: drive the `Reader` with a fake frame stream (the socket replaced by an
/// in-memory iterator) and collect the normalized events it emits. Each call models one
/// connection; `pump` returns when the stream ends — i.e. a disconnect.
// The `Err` is the stream API's `tungstenite::Error` (large, but never constructed here —
// these frames are all `Ok`); the lint is irrelevant to fixture glue.
#[allow(clippy::result_large_err)]
async fn session(frames: &[&str]) -> Vec<MarketEvent> {
    let mut out = Vec::new();
    let stream = futures_util::stream::iter(
        frames
            .iter()
            .map(|f| Ok(Message::Text(f.to_string())))
            .collect::<Vec<_>>(),
    );
    Reader::new(btc, ManualClock::new(0), FixedWall, |e| out.push(e))
        .pump(stream)
        .await
        .unwrap();
    out
}

#[tokio::test]
async fn book_recovers_cleanly_from_the_snapshot_after_a_forced_disconnect() {
    let mut engine = Engine::new();

    // Session 1: connect, seed, then the one-sided update lands right as the link drops.
    for event in session(&[SNAP_PRE, BBO_ONE_SIDED]).await {
        engine.apply(event);
    }
    let degraded = engine.book(BTC).expect("seeded from the first snapshot");
    assert!(
        degraded.best_ask().is_none(),
        "ask side emptied before the disconnect"
    );
    assert_eq!(
        degraded.mid(),
        None,
        "no fair value while degraded — the engine must not quote"
    );

    // --- forced disconnect: the stream ended; the supervisor reconnects and re-subscribes ---

    // Session 2: the reconnect's first l2Book is a full isSnapshot at the moved market.
    for event in session(&[SNAP_POST]).await {
        engine.apply(event);
    }
    let book = engine.book(BTC).expect("still present after reseed");

    // Both sides are whole again, fair value is restored, and the book is clean.
    assert!(!book.is_crossed());
    assert_eq!(book.best_bid().unwrap().price().as_f64(), 105_000.0);
    assert_eq!(book.best_ask().unwrap().price().as_f64(), 105_001.0);
    assert_eq!(book.mid(), Some(105_000.5));
    assert_eq!(book.bids().len(), 2);
    assert_eq!(book.asks().len(), 2);

    // No level from before the gap survived the reseed — the snapshot is authoritative.
    let stale = [104_250.5, 104_250.0, 104_249.0, 104_251.0, 104_252.0];
    assert!(
        book.bids()
            .iter()
            .chain(book.asks())
            .all(|l| !stale.contains(&l.price().as_f64())),
        "a stale pre-disconnect level leaked through the resync"
    );
}
