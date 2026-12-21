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
