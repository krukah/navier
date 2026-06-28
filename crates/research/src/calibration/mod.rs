//! Fitting the SIGNALS §10 priors from recorded data: the [`calibrate`] driver and its OFI
//! price-impact regression (the [`Fit`] OLS over [`Sample`] rows), the Stoikov microprice `g(I)`
//! table fit ([`microprice`]/[`Micro`]), plus the reservoir VPIN volume-bucket refit
//! ([`fit`]/[`bucket_usd`]).

mod calibrate;
mod fit;
mod microprice;
mod reservoir;
mod sample;

pub use calibrate::*;
pub use fit::*;
pub use microprice::*;
pub use reservoir::*;
pub use sample::*;
