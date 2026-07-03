//! Normalized DTOs the UI reads and writes, all in `base` vocabulary. The `Venue` impl maps its
//! own venue types into these; the UI never sees a raw exchange payload.

use base::{Instrument, Pxx, Qty};

/// Time-in-force for a manual order. Mirrors the venue's three modes without naming any exchange:
/// `Alo` posts (maker/post-only), `Ioc` takes (immediate-or-cancel), `Gtc` rests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderTif {
    /// Add-liquidity-only: post-only maker order, rejected if it would cross.
    Alo,
    /// Immediate-or-cancel: take whatever is available now, cancel the rest.
    Ioc,
    /// Good-till-cancelled: rest until filled or cancelled.
    Gtc,
}

impl OrderTif {
    /// Short label for display (`ALO`/`IOC`/`GTC`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Alo => "ALO",
            Self::Ioc => "IOC",
            Self::Gtc => "GTC",
        }
    }
}

/// A fully-formed, venue-valid manual order — the output of the order form and the input to
/// [`super::Venue::submit`]. `px`/`sz` are already rounded through the instrument's tick/lot rules,
/// so an invalid order cannot be constructed.
#[derive(Clone, Debug)]
pub struct OrderRequest {
    instrument: Instrument,
    is_buy: bool,
    px: Pxx,
    sz: Qty,
    reduce_only: bool,
    tif: OrderTif,
}

impl OrderRequest {
    /// Assemble a request from already-validated parts.
    pub fn new(
        instrument: Instrument,
        is_buy: bool,
        px: Pxx,
        sz: Qty,
        reduce_only: bool,
        tif: OrderTif,
    ) -> Self {
        Self {
            instrument,
            is_buy,
            px,
            sz,
            reduce_only,
            tif,
        }
    }

    /// The instrument being traded.
    pub fn instrument(&self) -> &Instrument {
        &self.instrument
    }

    /// Buy (bid) when true, sell (ask) when false.
    pub fn is_buy(&self) -> bool {
        self.is_buy
    }

    /// The venue-valid limit price.
    pub fn px(&self) -> Pxx {
        self.px
    }

    /// The venue-valid size.
    pub fn sz(&self) -> Qty {
        self.sz
    }

    /// Whether the order may only reduce an existing position.
    pub fn reduce_only(&self) -> bool {
        self.reduce_only
    }

    /// The time-in-force.
    pub fn tif(&self) -> OrderTif {
        self.tif
    }
}

/// One open position from the account snapshot.
#[derive(Clone, Debug)]
pub struct Position {
    coin: String,
    szi: f64,
    entry_px: f64,
    upnl: f64,
}

impl Position {
    /// Build a position row.
    pub fn new(coin: impl Into<String>, szi: f64, entry_px: f64, upnl: f64) -> Self {
        Self {
            coin: coin.into(),
            szi,
            entry_px,
            upnl,
        }
    }

    /// The instrument symbol (e.g. `"ETH"`).
    pub fn coin(&self) -> &str {
        &self.coin
    }

    /// Signed position size — positive long, negative short.
    pub fn szi(&self) -> f64 {
        self.szi
    }

    /// Average entry price.
    pub fn entry_px(&self) -> f64 {
        self.entry_px
    }

    /// Unrealized PnL in USDC.
    pub fn upnl(&self) -> f64 {
        self.upnl
    }
}

/// Account margin summary plus open positions, queried on demand for the cockpit header.
#[derive(Clone, Debug, Default)]
pub struct AccountSnapshot {
    account_value: f64,
    margin_ratio: f64,
    positions: Vec<Position>,
}

impl AccountSnapshot {
    /// Build a snapshot.
    pub fn new(account_value: f64, margin_ratio: f64, positions: Vec<Position>) -> Self {
        Self {
            account_value,
            margin_ratio,
            positions,
        }
    }

    /// Total account value in USDC (margin + uPnL).
    pub fn account_value(&self) -> f64 {
        self.account_value
    }

    /// Maintenance-margin health: `maintenance_margin / account_value`. Liquidation at `1.0`.
    pub fn margin_ratio(&self) -> f64 {
        self.margin_ratio
    }

    /// The open positions.
    pub fn positions(&self) -> &[Position] {
        &self.positions
    }
}

/// One resting order — its instrument and venue order id, enough to display and cancel it.
#[derive(Clone, Debug)]
pub struct RestingOrder {
    coin: String,
    oid: u64,
}

impl RestingOrder {
    /// Build a resting-order row.
    pub fn new(coin: impl Into<String>, oid: u64) -> Self {
        Self {
            coin: coin.into(),
            oid,
        }
    }

    /// The instrument symbol.
    pub fn coin(&self) -> &str {
        &self.coin
    }

    /// The venue order id — the cancel handle.
    pub fn oid(&self) -> u64 {
        self.oid
    }
}
