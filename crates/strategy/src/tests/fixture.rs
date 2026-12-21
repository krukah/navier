use base::{AssetId, Exec, Level, Notional, Pxx, Qty, Side, StrategyId};

use crate::QuoteIntent;

/// Test-literal constructors for the fixed-point types and quote intents.
pub(super) struct Fixture;

impl Fixture {
    #[allow(clippy::cast_possible_truncation, reason = "test literals sit far inside i64 at the 1e-8 scale")]
    fn mantissa(v: f64) -> i64 {
        (v * 1e8) as i64
    }

    pub(super) fn px(v: f64) -> Pxx {
        Pxx::from_mantissa(Self::mantissa(v))
    }

    pub(super) fn qty(v: f64) -> Qty {
        Qty::from_mantissa(Self::mantissa(v))
    }

    pub(super) fn usd(v: f64) -> Notional {
        Notional::of(Self::px(v), Self::qty(1.0))
    }

    pub(super) fn lvl(px: f64, sz: f64) -> Level {
        Level::new(Self::px(px), Self::qty(sz))
    }

    /// A maker intent on asset 0 from strategy `src`.
    pub(super) fn intent(src: u16, side: Side, price: f64, size: f64) -> QuoteIntent {
        QuoteIntent::new(StrategyId::new(src), AssetId::new(0), side, Exec::new(Self::px(price), Self::qty(size)))
    }

    /// A raw-mantissa bid from strategy 1 on asset 0.
    pub(super) fn bid(px: i64, qty: i64) -> QuoteIntent {
        QuoteIntent::new(
            StrategyId::new(1),
            AssetId::new(0),
            Side::Bid,
            Exec::new(Pxx::from_mantissa(px), Qty::from_mantissa(qty)),
        )
    }
}
