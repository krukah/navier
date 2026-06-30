//! One-shot manual order — sign a single order action and submit it over REST `/exchange`, off the
//! live WS `post` path, so it stands alone from the running [`ActionSender`] (the same standalone
//! pattern as [`cancel_orders`](crate::cancel_orders) and [`update_leverage`](crate::update_leverage)).
//!
//! This is the operator's manual-execution primitive: a `flatten`/`order` subcommand that needs to
//! place one order outside the engine. Unlike the live quoting path (which is `Alo`-only, see
//! `translate`), this exposes the [`Tif`] so the operator can take liquidity with `Ioc` — used both
//! to unwind inventory and to free address rate-limit budget (1 request per USDC traded).

use base::Cloid;
use base::Pxx;
use base::Qty;
use venue::VenueError;

use crate::AgentWallet;
use crate::ExchangeRequest;
use crate::L1Action;
use crate::Network;
use crate::OrderAction;
use crate::OrderWire;
use crate::Tif;
use crate::round_px;
use crate::wire_decimal;

/// Sign one `order` action placing a single order and submit it over REST `/exchange`, returning the
/// venue response. `px`/`sz` are venue-valid `base` types (built via `Instrument::price`/`qty`); the
/// price is directionally re-rounded to 5 sig figs here (idempotent on an already-valid price), the
/// same conversion the live `translate` path applies. A fresh wall-ms `nonce` — no live `Execution`
/// nonce cursor runs alongside this one-shot, so there is no race.
#[allow(clippy::too_many_arguments)]
pub async fn place_order(
    wallet: &AgentWallet,
    network: Network,
    asset: u32,
    is_buy: bool,
    px: Pxx,
    sz: Qty,
    reduce_only: bool,
    tif: Tif,
    cloid: Cloid,
    nonce: u64,
) -> Result<String, VenueError> {
    let wire = OrderWire::new(
        asset,
        is_buy,
        wire_decimal(round_px(px.mantissa(), is_buy)),
        wire_decimal(sz.mantissa()),
        reduce_only,
        tif,
        Some(format!("0x{:032x}", cloid.get())),
    );
    let action = L1Action::Order(OrderAction::new(vec![wire]));
    let request = ExchangeRequest::sign(wallet, action, nonce, None, None, vec![cloid])
        .map_err(|e| VenueError::Rejected(e.to_string()))?;
    let response = reqwest::Client::new()
        .post(format!("{}/exchange", network.rest_url()))
        .json(&request)
        .send()
        .await
        .map_err(|e| VenueError::Transport(e.to_string()))?;
    response
        .text()
        .await
        .map_err(|e| VenueError::Transport(e.to_string()))
}
