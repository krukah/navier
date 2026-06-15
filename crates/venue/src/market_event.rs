//! The normalized inbound event crossing the ingress ring. SKETCH (ADR-0004).

use base::{AssetId, Cloid, Level, MonoInstant, Oid, Price, Qty, Side, WallMs};

use crate::trade::Trade;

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
    /// Funding / asset-context update (rate, oracle/mark price, next-funding time).
    /// Funding is hourly on the oracle price (CLAUDE.md §5.5); fields are sketched.
    FundingCtx {
        /// Instrument.
        asset: AssetId,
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
        price: Price,
        /// Fill size.
        qty: Qty,
        /// Engine monotonic receive time.
        t_mono: MonoInstant,
    },
}
