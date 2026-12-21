use base::{AssetId, Cloid, MonoInstant, Notional, Pxx, Side};
use venue::{MarketEvent, Trade};

use crate::model::FillModel;

/// One of our resting orders in the sim, keyed by [`Cloid`].
pub(super) struct RestingSim {
    asset: AssetId,
    side: Side,
    price: Pxx,
    fill: Box<dyn FillModel>,
    live_at: MonoInstant,
}

impl RestingSim {
    pub(super) fn new(asset: AssetId, side: Side, price: Pxx, fill: Box<dyn FillModel>, live_at: MonoInstant) -> Self {
        Self {
            asset,
            side,
            price,
            fill,
            live_at,
        }
    }

    /// Whether `trade` at `now` can match this order: same instrument, activation strictly passed.
    pub(super) fn is_live_for(&self, trade: &Trade, now: MonoInstant) -> bool {
        self.asset == trade.asset() && now > self.live_at
    }

    /// Match one public trade: an `OwnFill` at our resting price if it newly fills any size.
    pub(super) fn on_trade(&mut self, cloid: Cloid, trade: &Trade, now: MonoInstant) -> Option<MarketEvent> {
        let qty = self.fill.on_trade(trade.aggressor(), trade.exec());
        (qty.mantissa() > 0).then(|| MarketEvent::OwnFill {
            asset: self.asset,
            cloid,
            side: self.side,
            price: self.price,
            qty,
            // The ledger applies `Fees`; the event carries no venue-reported fee.
            fee: Notional::from_mantissa(0),
            t_mono: now,
        })
    }

    /// Whether the order is fully filled.
    pub(super) fn is_filled(&self) -> bool {
        self.fill.is_filled()
    }
}
