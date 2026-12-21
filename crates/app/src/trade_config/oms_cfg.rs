use base::{Pxx, Qty};
use oms::Oms;
use serde::Deserialize;

use crate::from_decimal::FromDecimal;

/// The `[oms]` no-churn tolerance band.
#[derive(Debug, Deserialize)]
pub(crate) struct OmsCfg {
    price_tol: f64,
    qty_tol: f64,
}

impl OmsCfg {
    pub(crate) fn oms(&self) -> Oms {
        Oms::new(Pxx::from_f64(self.price_tol()), Qty::from_f64(self.qty_tol()))
    }

    const fn price_tol(&self) -> f64 {
        self.price_tol
    }

    const fn qty_tol(&self) -> f64 {
        self.qty_tol
    }
}
