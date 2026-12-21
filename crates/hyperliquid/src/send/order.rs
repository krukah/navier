//! One-shot manual order over REST `/exchange`, like [`AgentWallet::cancel_orders`]. Unlike the
//! `Alo`-only quoting path it exposes the [`Tif`], so the operator's `flatten`/`order` tooling can
//! take liquidity with `Ioc` — to unwind inventory or free address rate-limit budget.

use base::Cloid;
use base::Pxx;
use base::Qty;
use venue::VenueError;

use crate::AgentWallet;
use crate::ExchangeRequest;
use crate::L1Action;
use crate::OrderAction;
use crate::OrderWire;
use crate::Tif;

impl AgentWallet {
    /// Sign one single-order `order` action and submit it, returning the venue response. The
    /// price is directionally re-rounded to 5 sig figs (idempotent on a valid price), as on the
    /// live path; `nonce` is a fresh wall-ms, since no live `Execution` cursor runs alongside.
    /// Takes one argument per wire order field, hence the `too_many_arguments` allow.
    #[allow(clippy::too_many_arguments)]
    pub async fn place_order(
        &self,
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
            OrderWire::decimal(OrderWire::round_px(px.mantissa(), is_buy)),
            OrderWire::decimal(sz.mantissa()),
            reduce_only,
            tif,
            Some(OrderWire::cloid_hex(cloid)),
        );
        let action = L1Action::Order(OrderAction::new(vec![wire]));
        ExchangeRequest::sign(self, action, nonce, None, None, vec![cloid])
            .map_err(|e| VenueError::Rejected(e.to_string()))?
            .submit(self.network())
            .await
    }
}
