//! The `probe` subcommand: dump the first few raw WS frames for a channel/coin — for verifying
//! wire shapes against the live venue.

use anyhow::Result;

use crate::session::HL_WS;

/// Dump the first few raw frames of a WS `channel` for `coin`.
pub(crate) async fn run(channel: String, coin: String) -> Result<()> {
    for frame in hyperliquid::probe_frames(HL_WS, &channel, &coin, 3).await? {
        println!("{frame}");
    }
    Ok(())
}
