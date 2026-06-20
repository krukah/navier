//! A strategy's desired quote, expressed around fair value — not an order (FRAMEWORK §3.1).

use base::*;

use crate::urgency::Urgency;

/// One desired resting quote a [`Strategy`](crate::Strategy) emits around the shared fair
/// value — **not** a wire order. The Allocator nets and merges these into one target book per
/// instrument before risk/OMS (FRAMEWORK §4); a strategy never reaches the venue.
///
/// Built maker-only (`Alo`) and not reduce-only by default — the MM/CARRY posture; PREDICTION
/// opts into [`taking`](QuoteIntent::taking) for a budgeted cross. The price/size are already
/// tick/lot-valid `base` newtypes: float-to-newtype conversion happens before the intent
/// leaves the strategy (FRAMEWORK §1, rule 3), and the `$10` min-notional is enforced
/// downstream at target-book emission.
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
    pub fn taking(self) -> Self {
        Self {
            maker_only: false,
            ..self
        }
    }

    /// Mark this intent reduce-only (it may only shrink the current position).
    pub fn reduce_only(self) -> Self {
        Self {
            reduce_only: true,
            ..self
        }
    }

    /// Set the chase urgency.
    pub fn with_urgency(self, urgency: Urgency) -> Self {
        Self { urgency, ..self }
    }

    /// The strategy that originated this intent (netting/attribution key).
    pub fn source(&self) -> StrategyId {
        self.source
    }

    /// The instrument.
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// The side.
    pub fn side(&self) -> Side {
        self.side
    }

    /// The price and size.
    pub fn exec(&self) -> Exec {
        self.exec
    }

    /// The quote price.
    pub fn price(&self) -> Price {
        self.exec().price()
    }

    /// The quote size.
    pub fn qty(&self) -> Qty {
        self.exec().qty()
    }

    /// Whether the quote is maker-only (`Alo`).
    pub fn is_maker_only(&self) -> bool {
        self.maker_only
    }

    /// Whether the quote may only reduce the position.
    pub fn is_reduce_only(&self) -> bool {
        self.reduce_only
    }

    /// The chase-urgency hint.
    pub fn urgency(&self) -> Urgency {
        self.urgency
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn intent() -> QuoteIntent {
        QuoteIntent::new(
            StrategyId::new(1),
            AssetId::new(0),
            Side::Bid,
            Exec::new(Price::from_mantissa(100), Qty::from_mantissa(5)),
        )
    }

    #[test]
    fn defaults_to_a_passive_maker_quote() {
        let q = intent();
        assert!(q.is_maker_only());
        assert!(!q.is_reduce_only());
        assert_eq!(q.urgency(), Urgency::Normal);
        assert_eq!(q.price(), Price::from_mantissa(100));
    }

    #[test]
    fn builders_flip_only_their_own_field() {
        let q = intent()
            .taking()
            .reduce_only()
            .with_urgency(Urgency::Urgent);
        assert!(!q.is_maker_only());
        assert!(q.is_reduce_only());
        assert_eq!(q.urgency(), Urgency::Urgent);
        assert_eq!(q.side(), Side::Bid); // untouched
    }
}
