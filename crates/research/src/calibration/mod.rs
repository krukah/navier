//! Fitting the SIGNALS §10 priors from recorded data: the [`Session`] report, the OFI
//! price-impact [`Fit`] over [`Sample`] rows, the Stoikov microprice `g(I)` table ([`Micro`]),
//! and the [`Reservoir`] VPIN volume-bucket refit.

mod fit;
mod microprice;
mod reservoir;
mod sample;
mod session;

#[cfg(test)]
mod tests;

pub use fit::*;
pub use microprice::*;
pub use reservoir::*;
pub use sample::*;
pub use session::*;
