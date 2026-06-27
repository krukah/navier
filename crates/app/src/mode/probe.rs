//! The `probe` subcommand: dump the first few raw WS frames for a channel/coin — for verifying
//! wire shapes against the live venue.

use anyhow::{Result, bail};

use crate::session::take_network;

/// `navier probe [testnet|mainnet] <channel> <coin>` — dump the first few raw WS frames of
/// `channel` for `coin`, for verifying wire shapes against the live venue.
pub(crate) async fn run(args: Vec<String>) -> Result<()> {
    let (network, rest) = take_network(args);
    let mut rest = rest.into_iter();
    let (channel, coin) = match (rest.next(), rest.next()) {
        (Some(channel), Some(coin)) => (channel, coin),
        _ => bail!("usage: navier probe [testnet|mainnet] <channel> <coin>"),
    };
    for frame in hyperliquid::probe_frames(network.ws_url(), &channel, &coin, 3).await? {
        println!("{frame}");
    }
    Ok(())
}
