use base::{AssetId, Exec, Level, MonoInstant, Notional, Pxx, Qty, WallMs};
use venue::MarketEvent;

use super::pair_quoter::PairQuoter;

/// Test-literal constructors for the fixed-point types and the market events the tests feed.
pub(super) struct Fixture;

impl Fixture {
    #[allow(clippy::cast_possible_truncation, reason = "test literals sit far inside i64 at the 1e-8 scale")]
    pub(super) fn mantissa(v: f64) -> i64 {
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

    pub(super) fn exec(px: f64, sz: f64) -> Exec {
        Exec::new(Self::px(px), Self::qty(sz))
    }

    /// A one-level-per-side L2 snapshot at time zero.
    pub(super) fn snapshot(asset: u32, bid: f64, ask: f64) -> MarketEvent {
        MarketEvent::L2Snapshot {
            asset: AssetId::new(asset),
            bids: vec![Self::lvl(bid, 1.0)],
            asks: vec![Self::lvl(ask, 1.0)],
            t_mono: MonoInstant::new(0),
            t_wall: WallMs::new(0),
        }
    }

    /// An empty L2 snapshot at time zero.
    pub(super) fn blank(asset: u32) -> MarketEvent {
        MarketEvent::L2Snapshot {
            asset: AssetId::new(asset),
            bids: Vec::new(),
            asks: Vec::new(),
            t_mono: MonoInstant::new(0),
            t_wall: WallMs::new(0),
        }
    }

    /// The seed book for asset 0: bid 100.0×3, ask 100.5×2 (microprice 100.3).
    pub(super) fn seed() -> MarketEvent {
        MarketEvent::L2Snapshot {
            asset: PairQuoter::ASSET,
            bids: vec![Self::lvl(100.0, 3.0)],
            asks: vec![Self::lvl(100.5, 2.0)],
            t_mono: MonoInstant::new(1),
            t_wall: WallMs::new(1),
        }
    }

    /// A funding context for asset 0 with oracle and mark both at `mark`.
    pub(super) fn funding(mark: f64) -> MarketEvent {
        MarketEvent::FundingCtx {
            asset: PairQuoter::ASSET,
            oracle: Self::px(mark),
            mark: Self::px(mark),
            funding: 0,
            t_mono: MonoInstant::new(2),
        }
    }
}
