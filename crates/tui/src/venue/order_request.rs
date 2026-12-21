//! A venue-valid manual order.

use base::{Instrument, Pxx, Qty};

use crate::venue::OrderTif;

/// A fully-formed, venue-valid manual order — the output of the order form and the input to
/// [`Venue::submit`](crate::Venue::submit). `px`/`sz` are already rounded through the instrument's tick/lot rules,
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
    #[must_use]
    pub fn new(instrument: Instrument, is_buy: bool, px: Pxx, sz: Qty, reduce_only: bool, tif: OrderTif) -> Self {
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
    #[must_use]
    pub fn instrument(&self) -> &Instrument {
        &self.instrument
    }

    /// Buy (bid) when true, sell (ask) when false.
    #[must_use]
    pub fn is_buy(&self) -> bool {
        self.is_buy
    }

    /// The venue-valid limit price.
    #[must_use]
    pub fn px(&self) -> Pxx {
        self.px
    }

    /// The venue-valid size.
    #[must_use]
    pub fn sz(&self) -> Qty {
        self.sz
    }

    /// Whether the order may only reduce an existing position.
    #[must_use]
    pub fn reduce_only(&self) -> bool {
        self.reduce_only
    }

    /// The time-in-force.
    #[must_use]
    pub fn tif(&self) -> OrderTif {
        self.tif
    }
}
