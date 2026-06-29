//! The simulation cost/fill models behind their seams: [`FeeModel`]/[`Fees`],
//! [`FillModel`]/[`MakerFill`]/[`ImmediateFill`], [`LatencyModel`]/[`Latency`], and
//! [`Funding`] accrual. Magnitudes and distributions are injected from calibration.

mod fee_model;
mod fees;
mod fill_model;
mod funding;
mod immediate_fill;
mod latency;
mod latency_model;
mod maker_fill;
mod margin;

pub use fee_model::*;
pub use fees::*;
pub use fill_model::*;
pub use funding::*;
pub use immediate_fill::*;
pub use latency::*;
pub use latency_model::*;
pub use maker_fill::*;
pub use margin::*;
