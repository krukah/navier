use base::{Notional, Qty};
use risk::Limits;
use serde::Deserialize;

use crate::from_decimal::FromDecimal;

/// The `[risk]` pre-trade limits.
#[derive(Debug, Deserialize)]
pub(crate) struct RiskCfg {
    price_band_bps: u32,
    max_level_qty: f64,
    max_level_notional: f64,
    inventory_cap: f64,
}

impl RiskCfg {
    pub(crate) fn limits(&self) -> Limits {
        Limits::new(
            self.price_band_bps(),
            Qty::from_f64(self.max_level_qty()),
            Notional::from_f64(self.max_level_notional()),
            Qty::from_f64(self.inventory_cap()),
        )
    }

    const fn inventory_cap(&self) -> f64 {
        self.inventory_cap
    }

    const fn max_level_notional(&self) -> f64 {
        self.max_level_notional
    }

    const fn max_level_qty(&self) -> f64 {
        self.max_level_qty
    }

    const fn price_band_bps(&self) -> u32 {
        self.price_band_bps
    }
}
