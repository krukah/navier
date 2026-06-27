//! The market-making family: the reference [`MicroPricer`] and its [`MmParams`]. The
//! `carry` and `prediction` families slot in as sibling groups.

mod micropricer;
mod params;

pub use micropricer::*;
pub use params::*;
