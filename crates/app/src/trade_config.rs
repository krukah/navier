//! Load the live-loop parameters (`config/trade.toml`) into the typed objects `navier trade` runs
//! with. The file is authoritative and has no built-in fallback, so the loop is always deliberately
//! parameterized before it places an order. Signal params come from [`Calibration`](crate::calibration::Calibration).

mod budget_cfg;
mod dead_man;
mod margin_cfg;
mod oms_cfg;
mod risk_cfg;
mod strategy_cfg;

use std::path::Path;
use std::time::Duration;

use oms::Oms;
use risk::Limits;
use serde::Deserialize;
use strategy::{Budget, MmParams};

use budget_cfg::BudgetCfg;
use dead_man::DeadMan;
use margin_cfg::MarginCfg;
use oms_cfg::OmsCfg;
use risk_cfg::RiskCfg;
use strategy_cfg::StrategyCfg;

use crate::app_error::AppError;

/// The `config/trade.toml` parameters for the live `trade` loop.
#[derive(Debug, Deserialize)]
pub(crate) struct TradeConfig {
    coins: Vec<String>,
    strategy: StrategyCfg,
    #[serde(default)]
    margin: Option<MarginCfg>,
    budget: BudgetCfg,
    risk: RiskCfg,
    oms: OmsCfg,
    dead_man: DeadMan,
}

impl TradeConfig {
    /// Parse the trade config at `path`.
    pub(crate) fn load(path: impl AsRef<Path>) -> Result<Self, AppError> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|source| AppError::Read {
            path: path.to_owned(),
            source,
        })?;
        toml::from_str(&text).map_err(|source| AppError::Parse {
            path: path.to_owned(),
            source,
        })
    }

    /// The serde default for a switch the config may omit: on.
    pub(crate) fn on() -> bool {
        true
    }

    /// The perps to quote (validated against the live universe by the caller).
    pub(crate) fn coins(&self) -> &[String] {
        &self.coins
    }

    /// The MM quote-ladder parameters.
    pub(crate) fn mm_params(&self) -> MmParams {
        self.strategy.mm_params()
    }

    /// Desired `(is_cross, leverage)` to set per coin at startup, if the `[margin]` section is
    /// present. The caller clamps `leverage` to each coin's venue `maxLeverage` before sending.
    pub(crate) fn margin(&self) -> Option<(bool, u32)> {
        self.margin_cfg().map(MarginCfg::margin)
    }

    const fn margin_cfg(&self) -> Option<&MarginCfg> {
        self.margin.as_ref()
    }

    /// The per-instrument composition budget.
    pub(crate) fn budget(&self) -> Budget {
        self.budget.budget()
    }

    /// The pre-trade risk limits.
    pub(crate) fn limits(&self) -> Limits {
        self.risk.limits()
    }

    /// The OMS no-churn tolerance band.
    pub(crate) fn oms(&self) -> Oms {
        self.oms.oms()
    }

    /// Whether to arm the dead-man's switch at all. HL volume-gates `scheduleCancel` (≥ $1M traded),
    /// so a fresh account must disable it or every arm is rejected.
    pub(crate) fn dead_man_enabled(&self) -> bool {
        self.dead_man.enabled()
    }

    /// How far out to schedule the dead-man's cancel.
    pub(crate) fn dead_man_lead_ms(&self) -> u64 {
        self.dead_man.lead_ms()
    }

    /// How often to re-arm the dead-man's switch.
    pub(crate) fn dead_man_refresh(&self) -> Duration {
        self.dead_man.refresh()
    }
}
