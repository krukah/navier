//! The typed journal payloads, one per [`kind`](crate::kind) tag. Each carries [`Stamps`]
//! (three clocks) plus the normalized event data, with a fixed little-endian layout via
//! [`crate::codec`]. `decode` returns `None` on a short/garbled body rather than panicking.
//!
//! Records mirror normalized `MarketEvent`s and our own order/fill stream (RESEARCH §1.1).
//! `AssetCtx`/`OwnOrder`/`OwnFill`/`Control` are defined ahead of their producers (the
//! funding/user channels and the supervisor land in later phases).

use base::{AssetId, Cloid, Level, Oid, Price, Qty, Side};

use crate::codec::{Reader, Writer};
use crate::stamps::Stamps;

/// Lifecycle state of one of our orders, as seen on `orderUpdates`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderStatus {
    /// Acknowledged and resting.
    Resting,
    /// Fully filled.
    Filled,
    /// Canceled (by us or the venue).
    Canceled,
    /// Rejected on submission.
    Rejected,
}

impl OrderStatus {
    /// The on-disk code.
    pub fn code(self) -> u8 {
        match self {
            OrderStatus::Resting => 0,
            OrderStatus::Filled => 1,
            OrderStatus::Canceled => 2,
            OrderStatus::Rejected => 3,
        }
    }

    /// Decode from the on-disk code.
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(OrderStatus::Resting),
            1 => Some(OrderStatus::Filled),
            2 => Some(OrderStatus::Canceled),
            3 => Some(OrderStatus::Rejected),
            _ => None,
        }
    }
}

/// A control-plane state transition worth recording (RESEARCH §1.1) so sim/post-mortem
/// know when we were blind or defensive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlEvent {
    /// A venue connection came up.
    Connected,
    /// A venue connection dropped.
    Disconnected,
    /// Channels were re-subscribed after a (re)connect.
    Resubscribed,
    /// State was re-seeded from snapshots/info queries.
    Resynced,
    /// The `scheduleCancel` dead-man's switch fired.
    ScheduleCancelFired,
    /// The rate-limit governor throttled sending.
    RateLimited,
}

impl ControlEvent {
    /// The on-disk code.
    pub fn code(self) -> u8 {
        match self {
            ControlEvent::Connected => 0,
            ControlEvent::Disconnected => 1,
            ControlEvent::Resubscribed => 2,
            ControlEvent::Resynced => 3,
            ControlEvent::ScheduleCancelFired => 4,
            ControlEvent::RateLimited => 5,
        }
    }

    /// Decode from the on-disk code.
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(ControlEvent::Connected),
            1 => Some(ControlEvent::Disconnected),
            2 => Some(ControlEvent::Resubscribed),
            3 => Some(ControlEvent::Resynced),
            4 => Some(ControlEvent::ScheduleCancelFired),
            5 => Some(ControlEvent::RateLimited),
            _ => None,
        }
    }
}

/// A recorded public trade ([`kind::TRADE`](crate::kind::TRADE)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradeRecord {
    stamps: Stamps,
    asset: AssetId,
    side: Side,
    price: Price,
    qty: Qty,
}

impl TradeRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// A trade record.
    pub fn new(stamps: Stamps, asset: AssetId, side: Side, price: Price, qty: Qty) -> Self {
        Self {
            stamps,
            asset,
            side,
            price,
            qty,
        }
    }

    /// The three clocks.
    pub fn stamps(&self) -> Stamps {
        self.stamps
    }

    /// The instrument.
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// The aggressor side.
    pub fn side(&self) -> Side {
        self.side
    }

    /// The execution price.
    pub fn price(&self) -> Price {
        self.price
    }

    /// The execution size.
    pub fn qty(&self) -> Qty {
        self.qty
    }

    /// Encode to the payload body.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf)
            .stamps(self.stamps)
            .asset(self.asset)
            .side(self.side)
            .price(self.price)
            .qty(self.qty);
        buf
    }

    /// Decode from a payload body.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            stamps: r.stamps()?,
            asset: r.asset()?,
            side: r.side()?,
            price: r.price()?,
            qty: r.qty()?,
        })
    }
}

/// A recorded best-bid/offer update ([`kind::BBO`](crate::kind::BBO)); either side may be
/// absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BboRecord {
    stamps: Stamps,
    asset: AssetId,
    bid: Option<Level>,
    ask: Option<Level>,
}

impl BboRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// A BBO record.
    pub fn new(stamps: Stamps, asset: AssetId, bid: Option<Level>, ask: Option<Level>) -> Self {
        Self {
            stamps,
            asset,
            bid,
            ask,
        }
    }

    /// The three clocks.
    pub fn stamps(&self) -> Stamps {
        self.stamps
    }

    /// The instrument.
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// The best bid, if any.
    pub fn bid(&self) -> Option<Level> {
        self.bid
    }

    /// The best ask, if any.
    pub fn ask(&self) -> Option<Level> {
        self.ask
    }

    /// Encode to the payload body.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf)
            .stamps(self.stamps)
            .asset(self.asset)
            .opt_level(self.bid)
            .opt_level(self.ask);
        buf
    }

    /// Decode from a payload body.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            stamps: r.stamps()?,
            asset: r.asset()?,
            bid: r.opt_level()?,
            ask: r.opt_level()?,
        })
    }
}

/// A recorded full L2 snapshot ([`kind::L2_SNAPSHOT`](crate::kind::L2_SNAPSHOT)); the
/// mandatory segment opener / resync seed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct L2SnapshotRecord {
    stamps: Stamps,
    asset: AssetId,
    bids: Vec<Level>,
    asks: Vec<Level>,
}

impl L2SnapshotRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// An L2 snapshot record (levels best-first).
    pub fn new(stamps: Stamps, asset: AssetId, bids: Vec<Level>, asks: Vec<Level>) -> Self {
        Self {
            stamps,
            asset,
            bids,
            asks,
        }
    }

    /// The three clocks.
    pub fn stamps(&self) -> Stamps {
        self.stamps
    }

    /// The instrument.
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// Bid levels, best first.
    pub fn bids(&self) -> &[Level] {
        &self.bids
    }

    /// Ask levels, best first.
    pub fn asks(&self) -> &[Level] {
        &self.asks
    }

    /// Encode to the payload body.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf)
            .stamps(self.stamps)
            .asset(self.asset)
            .levels(&self.bids)
            .levels(&self.asks);
        buf
    }

    /// Decode from a payload body.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            stamps: r.stamps()?,
            asset: r.asset()?,
            bids: r.levels()?,
            asks: r.levels()?,
        })
    }
}

/// A recorded funding / asset-context update ([`kind::ASSET_CTX`](crate::kind::ASSET_CTX)).
/// Keeps mark, oracle, and funding distinct — never conflated (CLAUDE.md §5.5). `funding`
/// is the hourly rate as a signed mantissa scaled by `10^SCALE_DECIMALS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AssetCtxRecord {
    stamps: Stamps,
    asset: AssetId,
    oracle: Price,
    mark: Price,
    funding: i64,
}

impl AssetCtxRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// An asset-context record.
    pub fn new(stamps: Stamps, asset: AssetId, oracle: Price, mark: Price, funding: i64) -> Self {
        Self {
            stamps,
            asset,
            oracle,
            mark,
            funding,
        }
    }

    /// The three clocks.
    pub fn stamps(&self) -> Stamps {
        self.stamps
    }

    /// The instrument.
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// Oracle price (drives funding).
    pub fn oracle(&self) -> Price {
        self.oracle
    }

    /// Mark price (drives margin/liquidation/PnL).
    pub fn mark(&self) -> Price {
        self.mark
    }

    /// Hourly funding rate, signed mantissa scaled by `10^SCALE_DECIMALS`.
    pub fn funding(&self) -> i64 {
        self.funding
    }

    /// Encode to the payload body.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf)
            .stamps(self.stamps)
            .asset(self.asset)
            .price(self.oracle)
            .price(self.mark)
            .i64(self.funding);
        buf
    }

    /// Decode from a payload body.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            stamps: r.stamps()?,
            asset: r.asset()?,
            oracle: r.price()?,
            mark: r.price()?,
            funding: r.i64()?,
        })
    }
}

/// A recorded update to one of our own orders ([`kind::OWN_ORDER`](crate::kind::OWN_ORDER)),
/// from `orderUpdates` or our own emission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnOrderRecord {
    stamps: Stamps,
    asset: AssetId,
    cloid: Cloid,
    oid: Option<Oid>,
    status: OrderStatus,
    side: Side,
    price: Price,
    qty: Qty,
}

impl OwnOrderRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// An own-order record.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        stamps: Stamps,
        asset: AssetId,
        cloid: Cloid,
        oid: Option<Oid>,
        status: OrderStatus,
        side: Side,
        price: Price,
        qty: Qty,
    ) -> Self {
        Self {
            stamps,
            asset,
            cloid,
            oid,
            status,
            side,
            price,
            qty,
        }
    }

    /// The three clocks.
    pub fn stamps(&self) -> Stamps {
        self.stamps
    }

    /// The instrument.
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// Our client order id.
    pub fn cloid(&self) -> Cloid {
        self.cloid
    }

    /// The venue order id, once assigned.
    pub fn oid(&self) -> Option<Oid> {
        self.oid
    }

    /// The order's lifecycle status.
    pub fn status(&self) -> OrderStatus {
        self.status
    }

    /// The order side.
    pub fn side(&self) -> Side {
        self.side
    }

    /// The order price.
    pub fn price(&self) -> Price {
        self.price
    }

    /// The order size.
    pub fn qty(&self) -> Qty {
        self.qty
    }

    /// Encode to the payload body.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf)
            .stamps(self.stamps)
            .asset(self.asset)
            .cloid(self.cloid)
            .opt_oid(self.oid)
            .u8(self.status.code())
            .side(self.side)
            .price(self.price)
            .qty(self.qty);
        buf
    }

    /// Decode from a payload body.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            stamps: r.stamps()?,
            asset: r.asset()?,
            cloid: r.cloid()?,
            oid: r.opt_oid()?,
            status: OrderStatus::from_code(r.u8()?)?,
            side: r.side()?,
            price: r.price()?,
            qty: r.qty()?,
        })
    }
}

/// A recorded fill of one of our orders ([`kind::OWN_FILL`](crate::kind::OWN_FILL)), from
/// `userFills`. `fee` is a signed mantissa scaled by `10^SCALE_DECIMALS` (sign convention
/// — maker rebate vs fee — is TODO-VERIFY, HYPERLIQUID §7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnFillRecord {
    stamps: Stamps,
    asset: AssetId,
    cloid: Cloid,
    side: Side,
    price: Price,
    qty: Qty,
    fee: i64,
    maker: bool,
}

impl OwnFillRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// An own-fill record.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        stamps: Stamps,
        asset: AssetId,
        cloid: Cloid,
        side: Side,
        price: Price,
        qty: Qty,
        fee: i64,
        maker: bool,
    ) -> Self {
        Self {
            stamps,
            asset,
            cloid,
            side,
            price,
            qty,
            fee,
            maker,
        }
    }

    /// The three clocks.
    pub fn stamps(&self) -> Stamps {
        self.stamps
    }

    /// The instrument.
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// The filled order's client order id.
    pub fn cloid(&self) -> Cloid {
        self.cloid
    }

    /// The fill side.
    pub fn side(&self) -> Side {
        self.side
    }

    /// The fill price.
    pub fn price(&self) -> Price {
        self.price
    }

    /// The fill size.
    pub fn qty(&self) -> Qty {
        self.qty
    }

    /// The fee paid (signed mantissa; sign convention TODO-VERIFY).
    pub fn fee(&self) -> i64 {
        self.fee
    }

    /// Whether we were the maker on this fill.
    pub fn maker(&self) -> bool {
        self.maker
    }

    /// Encode to the payload body.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf)
            .stamps(self.stamps)
            .asset(self.asset)
            .cloid(self.cloid)
            .side(self.side)
            .price(self.price)
            .qty(self.qty)
            .i64(self.fee)
            .bool(self.maker);
        buf
    }

    /// Decode from a payload body.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            stamps: r.stamps()?,
            asset: r.asset()?,
            cloid: r.cloid()?,
            side: r.side()?,
            price: r.price()?,
            qty: r.qty()?,
            fee: r.i64()?,
            maker: r.bool()?,
        })
    }
}

/// A recorded control-plane transition ([`kind::CONTROL`](crate::kind::CONTROL)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlRecord {
    stamps: Stamps,
    event: ControlEvent,
}

impl ControlRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// A control record.
    pub fn new(stamps: Stamps, event: ControlEvent) -> Self {
        Self { stamps, event }
    }

    /// The three clocks.
    pub fn stamps(&self) -> Stamps {
        self.stamps
    }

    /// The control transition.
    pub fn event(&self) -> ControlEvent {
        self.event
    }

    /// Encode to the payload body.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf)
            .stamps(self.stamps)
            .u8(self.event.code());
        buf
    }

    /// Decode from a payload body.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            stamps: r.stamps()?,
            event: ControlEvent::from_code(r.u8()?)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{JournalReader, JournalWriter, SegmentHeader, kind};
    use base::{MonoInstant, WallMs};

    fn stamps() -> Stamps {
        Stamps::new(
            MonoInstant(42),
            WallMs(1_700_000_000_001),
            Some(WallMs(1_700_000_000_000)),
        )
    }

    fn lvl(px: i64, sz: i64) -> Level {
        Level::new(Price::from_mantissa(px), Qty::from_mantissa(sz))
    }

    #[test]
    fn trade_round_trips() {
        let r = TradeRecord::new(
            stamps(),
            AssetId::new(2),
            Side::Ask,
            lvl(1, 1).price(),
            lvl(1, 9).qty(),
        );
        assert_eq!(TradeRecord::decode(&r.encode()), Some(r));
    }

    #[test]
    fn bbo_round_trips_with_missing_side() {
        let r = BboRecord::new(stamps(), AssetId::new(0), Some(lvl(100, 2)), None);
        assert_eq!(BboRecord::decode(&r.encode()), Some(r));
    }

    #[test]
    fn l2_snapshot_round_trips() {
        let r = L2SnapshotRecord::new(
            stamps(),
            AssetId::new(1),
            vec![lvl(100, 1), lvl(99, 5)],
            vec![lvl(101, 2)],
        );
        assert_eq!(L2SnapshotRecord::decode(&r.encode()), Some(r.clone()));
        assert_eq!(r.bids().len(), 2);
    }

    #[test]
    fn asset_ctx_round_trips() {
        let r = AssetCtxRecord::new(
            stamps(),
            AssetId::new(0),
            lvl(50, 0).price(),
            lvl(51, 0).price(),
            -1234,
        );
        assert_eq!(AssetCtxRecord::decode(&r.encode()), Some(r));
    }

    #[test]
    fn own_order_round_trips() {
        let r = OwnOrderRecord::new(
            stamps(),
            AssetId::new(0),
            Cloid::new(0xdead_beef),
            Some(Oid::new(99)),
            OrderStatus::Resting,
            Side::Bid,
            lvl(100, 0).price(),
            lvl(0, 3).qty(),
        );
        assert_eq!(OwnOrderRecord::decode(&r.encode()), Some(r));
    }

    #[test]
    fn own_fill_round_trips() {
        let r = OwnFillRecord::new(
            stamps(),
            AssetId::new(0),
            Cloid::new(7),
            Side::Ask,
            lvl(100, 0).price(),
            lvl(0, 2).qty(),
            -5,
            true,
        );
        assert_eq!(OwnFillRecord::decode(&r.encode()), Some(r));
    }

    #[test]
    fn control_round_trips() {
        let r = ControlRecord::new(stamps(), ControlEvent::ScheduleCancelFired);
        assert_eq!(ControlRecord::decode(&r.encode()), Some(r));
    }

    #[test]
    fn short_payloads_decode_to_none() {
        assert_eq!(TradeRecord::decode(&[0u8; 4]), None);
        assert_eq!(L2SnapshotRecord::decode(&[0u8; 2]), None);
        assert_eq!(OwnOrderRecord::decode(&[0u8; 8]), None);
    }

    #[test]
    fn records_round_trip_through_journal_frames() {
        let mut buf = Vec::new();
        let mut w =
            JournalWriter::create(&mut buf, SegmentHeader::new(MonoInstant(0), WallMs(0))).unwrap();
        let bbo = BboRecord::new(
            stamps(),
            AssetId::new(0),
            Some(lvl(100, 2)),
            Some(lvl(101, 3)),
        );
        w.append(kind::BBO, BboRecord::SCHEMA_VERSION, &bbo.encode())
            .unwrap();
        w.flush().unwrap();
        let (_, mut r) = JournalReader::open(buf.as_slice()).unwrap();
        let frame = r.next_frame().unwrap().unwrap();
        assert_eq!(frame.tag(), kind::BBO);
        assert_eq!(BboRecord::decode(frame.payload()), Some(bbo));
    }
}
