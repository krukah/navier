//! The simulation cost/fill models behind their seams: [`FeeModel`]/[`Fees`],
//! [`FillModel`]/[`MakerFill`]/[`TakerFill`], [`LatencyModel`]/[`Latency`], the [`MarginModel`]
//! liquidation check, and [`Funding`] accrual. Magnitudes and distributions are injected from
//! calibration.

mod fee;
mod fill;
mod funding;
mod latency;
mod margin;

pub use fee::*;
pub use fill::*;
pub use funding::*;
pub use latency::*;
pub use margin::*;
