//! Load the live-loop parameters (`config/trade.toml`) into the typed objects `navier trade` runs
//! with — the quote ladder, composition budget, risk limits, OMS band, universe, and dead-man's
//! switch. The file is authoritative; there is no built-in fallback, so the loop is always
//! deliberately parameterized before it places an order. Signal/substrate params come separately
//! from `config/calibration.toml` (see [`Calibration`](crate::calibration::Calibration)).

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use base::{Notional, Pxx, Qty};
use oms::Oms;
use risk::Limits;
use serde::Deserialize;
use strategy::{Budget, MmParams};

/// A config price/size value → fixed-point newtype (scale `10^8`, the `base` mantissa). This is the
/// edge conversion (startup, once); no `f64` survives onto the order path (CONVENTIONS §1).
fn px(v: f64) -> Pxx {
    Pxx::from_mantissa((v * 1e8) as i64)
}

fn qty(v: f64) -> Qty {
    Qty::from_mantissa((v * 1e8) as i64)
}

fn usd(v: f64) -> Notional {
    Notional::of(px(v), qty(1.0))
}

/// The `config/trade.toml` parameters for the live `trade` loop.
#[derive(Debug, Deserialize)]
pub(crate) struct TradeConfig {
    coins: Vec<String>,
    strategy: Strategy,
    #[serde(default)]
    margin: Option<MarginCfg>,
    budget: BudgetCfg,
    risk: RiskCfg,
    oms: OmsCfg,
    dead_man: DeadMan,
}

#[derive(Debug, Deserialize)]
struct MarginCfg {
    #[serde(default = "default_true")]
    cross: bool,
    leverage: u32,
}

#[derive(Debug, Deserialize)]
struct Strategy {
    half: f64,
    step: f64,
    rungs: u8,
    size: f64,
    #[serde(default)]
    skew: f64,
}

#[derive(Debug, Deserialize)]
struct BudgetCfg {
    max_levels: usize,
    max_notional: f64,
}

#[derive(Debug, Deserialize)]
struct RiskCfg {
    price_band_bps: u32,
    max_level_qty: f64,
    max_level_notional: f64,
    inventory_cap: f64,
}

#[derive(Debug, Deserialize)]
struct OmsCfg {
    price_tol: f64,
    qty_tol: f64,
}

#[derive(Debug, Deserialize)]
struct DeadMan {
    #[serde(default = "default_true")]
    enabled: bool,
    lead_ms: u64,
    refresh_secs: u64,
}

/// `enabled` defaults to true when the config omits it — the dead-man's switch is on by default.
fn default_true() -> bool {
    true
}

impl TradeConfig {
    /// Parse the trade config at `path`.
    pub(crate) fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading trade config {}", path.display()))?;
        toml::from_str(&text).with_context(|| format!("parsing trade config {}", path.display()))
    }

    /// The perps to quote (validated against the live universe by the caller).
    pub(crate) fn coins(&self) -> &[String] {
        &self.coins
    }

    /// The MM quote-ladder parameters.
    pub(crate) fn mm_params(&self) -> MmParams {
        MmParams::new(
            px(self.strategy.half),
            px(self.strategy.step),
            self.strategy.rungs,
            qty(self.strategy.size),
            px(self.strategy.skew),
        )
    }

    /// Desired `(is_cross, leverage)` to set per coin at startup, if the `[margin]` section is
    /// present. The caller clamps `leverage` to each coin's venue `maxLeverage` before sending.
    pub(crate) fn margin(&self) -> Option<(bool, u32)> {
        self.margin.as_ref().map(|m| (m.cross, m.leverage))
    }

    /// The per-instrument composition budget.
    pub(crate) fn budget(&self) -> Budget {
        Budget::new(self.budget.max_levels, usd(self.budget.max_notional))
    }

    /// The pre-trade risk limits.
    pub(crate) fn limits(&self) -> Limits {
        Limits::new(
            self.risk.price_band_bps,
            qty(self.risk.max_level_qty),
            usd(self.risk.max_level_notional),
            qty(self.risk.inventory_cap),
        )
    }

    /// The OMS no-churn tolerance band.
    pub(crate) fn oms(&self) -> Oms {
        Oms::new(px(self.oms.price_tol), qty(self.oms.qty_tol))
    }

    /// Whether to arm the dead-man's switch at all. HL volume-gates `scheduleCancel` (≥ $1M traded),
    /// so a fresh account must disable it or every arm is rejected.
    pub(crate) fn dead_man_enabled(&self) -> bool {
        self.dead_man.enabled
    }

    /// How far out to schedule the dead-man's cancel.
    pub(crate) fn dead_man_lead_ms(&self) -> u64 {
        self.dead_man.lead_ms
    }

    /// How often to re-arm the dead-man's switch.
    pub(crate) fn dead_man_refresh(&self) -> Duration {
        Duration::from_secs(self.dead_man.refresh_secs)
    }
}
