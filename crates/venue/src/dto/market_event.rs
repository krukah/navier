//! The normalized inbound event crossing the ingress ring. SKETCH (ADR-0004).

use base::{AssetId, Cloid, Level, MonoInstant, Notional, Oid, Pxx, Qty, Side, WallMs};

use crate::dto::Trade;

/// A normalized, `base`-typed event crossing the ingress ring: market data, or
/// our own order/fill activity looped back from the control plane (see ARCHITECTURE
/// "One quote cycle"). Venue-agnostic — the unit the engine drains each iteration.
///
/// Every event carries a monotonic engine timestamp and a wall timestamp; the recorder
/// additionally keeps the venue-supplied time (CONVENTIONS §3, ADR-0003).
#[derive(Clone, Debug, PartialEq)]
pub enum MarketEvent {
    /// A full L2 snapshot (the `isSnapshot` seed) for one instrument.
    L2Snapshot {
        /// Instrument.
        asset: AssetId,
        /// Bid levels, best first.
        bids: Vec<Level>,
        /// Ask levels, best first.
        asks: Vec<Level>,
        /// Engine monotonic receive time.
        t_mono: MonoInstant,
        /// Wall-clock receive time.
        t_wall: WallMs,
    },
    /// A best-bid/offer update.
    Bbo {
        /// Instrument.
        asset: AssetId,
        /// Best bid, if any.
        bid: Option<Level>,
        /// Best ask, if any.
        ask: Option<Level>,
        /// Engine monotonic receive time.
        t_mono: MonoInstant,
    },
    /// A public trade print.
    Trade {
        /// The trade.
        trade: Trade,
        /// Engine monotonic receive time.
        t_mono: MonoInstant,
    },
    /// Funding / asset-context update. Mark, oracle, and funding kept distinct — never
    /// conflated (CLAUDE.md §5.5). Funding is the hourly rate on the oracle price.
    FundingCtx {
        /// Instrument.
        asset: AssetId,
        /// Oracle price (drives funding).
        oracle: Pxx,
        /// Mark price (drives margin/liquidation/PnL).
        mark: Pxx,
        /// Hourly funding rate, signed mantissa scaled by `10^SCALE_DECIMALS`.
        funding: i64,
        /// Engine monotonic receive time.
        t_mono: MonoInstant,
    },
    /// One of our orders changed state at the venue (looped back so the engine learns
    /// its own resting state without blocking on the venue).
    OwnOrderUpdate {
        /// Instrument.
        asset: AssetId,
        /// Client order id.
        cloid: Cloid,
        /// Venue order id, once assigned.
        oid: Option<Oid>,
        /// Engine monotonic receive time.
        t_mono: MonoInstant,
    },
    /// One of our orders filled (looped back to update the inventory view).
    OwnFill {
        /// Instrument.
        asset: AssetId,
        /// Client order id.
        cloid: Cloid,
        /// Fill side.
        side: Side,
        /// Fill price.
        price: Pxx,
        /// Fill size.
        qty: Qty,
        /// Fee charged for this fill (USDC, signed — a maker rebate is negative). Sign convention
        /// is TODO-VERIFY (HYPERLIQUID §7). Zero for venues/sims that don't report a per-fill fee.
        fee: Notional,
        /// Engine monotonic receive time.
        t_mono: MonoInstant,
    },
}
