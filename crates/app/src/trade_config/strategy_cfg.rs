use base::{Pxx, Qty};
use serde::Deserialize;
use strategy::MmParams;

use crate::from_decimal::FromDecimal;

/// The `[strategy]` quote ladder, in decimal USD and coin units.
#[derive(Debug, Deserialize)]
pub(crate) struct StrategyCfg {
    half: f64,
    step: f64,
    rungs: u8,
    size: f64,
    #[serde(default)]
    skew: f64,
}

impl StrategyCfg {
    pub(crate) fn mm_params(&self) -> MmParams {
        MmParams::new(
            Pxx::from_f64(self.half()),
            Pxx::from_f64(self.step()),
            self.rungs(),
            Qty::from_f64(self.size()),
            Pxx::from_f64(self.skew()),
        )
    }

    const fn half(&self) -> f64 {
        self.half
    }

    const fn rungs(&self) -> u8 {
        self.rungs
    }

    const fn size(&self) -> f64 {
        self.size
    }

    const fn skew(&self) -> f64 {
        self.skew
    }

    const fn step(&self) -> f64 {
        self.step
    }
}
