//! A strategy's desired quote, expressed around fair value — not an order.

use base::*;

use crate::framework::Urgency;

/// One desired resting quote a [`Strategy`](crate::Strategy) emits around fair value, **not** a
/// wire order; the Allocator nets and merges these before risk/OMS. Maker-only (`Alo`) and not
/// reduce-only by default; [`taking`](QuoteIntent::taking) opts into a budgeted cross. Price and
/// size are already tick/lot-valid; the `$10` min notional is enforced at target-book emission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuoteIntent {
    source: StrategyId,
    asset: AssetId,
    side: Side,
    exec: Exec,
    maker_only: bool,
    reduce_only: bool,
    urgency: Urgency,
}

impl QuoteIntent {
    /// A maker-only, non-reduce-only quote at [`Urgency::Normal`] from `source`.
    #[must_use]
    pub fn new(source: StrategyId, asset: AssetId, side: Side, exec: Exec) -> Self {
        Self {
            source,
            asset,
            side,
            exec,
            maker_only: true,
            reduce_only: false,
            urgency: Urgency::default(),
        }
    }

    /// Mark this intent as a taker cross (`maker_only = false`) — PREDICTION's budgeted take.
    #[must_use]
    pub fn taking(self) -> Self {
        Self {
            maker_only: false,
            ..self
        }
    }

    /// Mark this intent reduce-only (it may only shrink the current position).
    #[must_use]
    pub fn reduce_only(self) -> Self {
        Self {
            reduce_only: true,
            ..self
        }
    }

    /// Set the chase urgency.
    #[must_use]
    pub fn with_urgency(self, urgency: Urgency) -> Self {
        Self { urgency, ..self }
    }

    /// The strategy that originated this intent (netting/attribution key).
    #[must_use]
    pub fn source(&self) -> StrategyId {
        self.source
    }

    /// The instrument.
    #[must_use]
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// The side.
    #[must_use]
    pub fn side(&self) -> Side {
        self.side
    }

    /// The price and size.
    #[must_use]
    pub fn exec(&self) -> Exec {
        self.exec
    }

    /// The quote price.
    #[must_use]
    pub fn price(&self) -> Pxx {
        self.exec().price()
    }

    /// The quote size.
    #[must_use]
    pub fn qty(&self) -> Qty {
        self.exec().qty()
    }

    /// Whether the quote is maker-only (`Alo`).
    #[must_use]
    pub fn is_maker_only(&self) -> bool {
        self.maker_only
    }

    /// Whether the quote may only reduce the position.
    #[must_use]
    pub fn is_reduce_only(&self) -> bool {
        self.reduce_only
    }

    /// The chase-urgency hint.
    #[must_use]
    pub fn urgency(&self) -> Urgency {
        self.urgency
    }
}
