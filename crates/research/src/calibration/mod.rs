//! Fitting the SIGNALS §10 priors from recorded data: the [`calibrate`] driver and its OFI
//! price-impact regression (the [`Fit`] OLS over [`Sample`] rows), plus the reservoir VPIN
//! volume-bucket refit ([`fit`]/[`bucket_usd`]).

mod calibrate;
mod fit;
mod reservoir;
mod sample;

pub use calibrate::{OFI_WINDOW_SECS, calibrate, ofi_impact, ofi_impact_value, read_signals};
pub use fit::Fit;
pub use reservoir::{DEFAULT_WEEK, bucket_usd, fit};
pub use sample::Sample;
