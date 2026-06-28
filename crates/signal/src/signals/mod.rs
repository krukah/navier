//! The feature accumulators computed over book + trade flow: best-level [`Ofi`] and
//! [`MultiOfi`], [`CVD`] signed trade-flow, [`Vpin`] toxicity, [`DepthImbalance`], and the
//! closed-form [`Fair`] value. Each folds over `base`/`book` types with windows injected.

mod cvd;
mod depth_imbalance;
mod fair;
mod micro;
mod multi_ofi;
mod ofi;
mod vpin;

pub use cvd::*;
pub use depth_imbalance::*;
pub use fair::*;
pub use micro::*;
pub use multi_ofi::*;
pub use ofi::*;
pub use vpin::*;
