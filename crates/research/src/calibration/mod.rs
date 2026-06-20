//! Fitting the SIGNALS §10 priors from recorded data: the [`calibrate`] driver and its OFI
//! price-impact regression (the [`Fit`] OLS over [`Sample`] rows), plus the reservoir VPIN
//! volume-bucket refit ([`fit`]/[`bucket_usd`]).

mod calibrate;
mod fit;
mod reservoir;
mod sample;

pub use calibrate::*;
pub use fit::*;
pub use reservoir::*;
pub use sample::*;
