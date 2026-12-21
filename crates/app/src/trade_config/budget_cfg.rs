use base::Notional;
use serde::Deserialize;
use strategy::Budget;

use crate::from_decimal::FromDecimal;

/// The `[budget]` per-instrument composition budget.
#[derive(Debug, Deserialize)]
pub(crate) struct BudgetCfg {
    max_levels: usize,
    max_notional: f64,
}

impl BudgetCfg {
    pub(crate) fn budget(&self) -> Budget {
        Budget::new(self.max_levels(), Notional::from_f64(self.max_notional()))
    }

    const fn max_levels(&self) -> usize {
        self.max_levels
    }

    const fn max_notional(&self) -> f64 {
        self.max_notional
    }
}
