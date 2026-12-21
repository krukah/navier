//! Throwaway: connect to HL and print the first RAW json frame of each channel, so we can model
//! the inbound WS DTOs against ground truth before turning on `deny_unknown_fields`.
//!
//!   cargo run -p hyperliquid --example `dump_frames` -- [testnet|mainnet] [COIN] [0xUSER]
//!
//! Public channels (l2Book/bbo/trades/activeAssetCtx) need no auth. Pass a user address (or set
//! `NAVIER_ACCOUNT_ADDRESS`) to also capture orderUpdates/userFills.

use std::collections::HashSet;
use std::env::{args, var};
use std::io::Write;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let a = args().collect::<Vec<String>>();
    let net = a.get(1).map_or("testnet", String::as_str);
    let coin = a.get(2).cloned().unwrap_or_else(|| "BTC".into());
    let user = a.get(3).cloned().or_else(|| var("NAVIER_ACCOUNT_ADDRESS").ok());
    let url = if net == "mainnet" {
        "wss://api.hyperliquid.xyz/ws"
    } else {
        "wss://api.hyperliquid-testnet.xyz/ws"
    };

    let (mut ws, _) = connect_async(url).await.expect("connect");
    let mut subs = vec![
        format!(r#"{{"type":"l2Book","coin":"{coin}"}}"#),
        format!(r#"{{"type":"bbo","coin":"{coin}"}}"#),
        format!(r#"{{"type":"trades","coin":"{coin}"}}"#),
        format!(r#"{{"type":"activeAssetCtx","coin":"{coin}"}}"#),
    ];
    if let Some(u) = &user {
        subs.push(format!(r#"{{"type":"orderUpdates","user":"{u}"}}"#));
        subs.push(format!(r#"{{"type":"userFills","user":"{u}"}}"#));
    }
    for s in &subs {
        ws.send(Message::Text(format!(r#"{{"method":"subscribe","subscription":{s}}}"#)))
            .await
            .unwrap();
    }
    let mut out = std::io::stdout().lock();
    let mut err = std::io::stderr().lock();
    writeln!(err, "subscribed {} channels on {net}/{coin}; capturing …", subs.len())?;

    let mut seen: HashSet<String> = HashSet::new();
    let want = if user.is_some() { 6 } else { 4 };
    let deadline = tokio::time::sleep(Duration::from_secs(30));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            () = &mut deadline => break,
            msg = ws.next() => {
                let Some(Ok(Message::Text(t))) = msg else { continue };
                let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
                let chan = v.get("channel").and_then(Value::as_str).unwrap_or("");
                if chan.is_empty() || chan == "subscriptionResponse" || !seen.insert(chan.to_string()) { continue; }
                // The point of the exercise: does the REAL frame survive `deny_unknown_fields`?
                let verdict = match hyperliquid::Inbound::parse(&t) {
                    Ok(_) => "PARSE OK".to_string(),
                    Err(e) => format!("PARSE FAIL: {e}"),
                };
                writeln!(out, "\n===== channel: {chan}  [{verdict}] =====")?;
                writeln!(out, "{}", serde_json::to_string_pretty(&v).unwrap())?;
                if seen.len() >= want { break; }
            }
        }
    }
    writeln!(err, "captured channels: {seen:?}")
}
