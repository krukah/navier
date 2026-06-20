//! The market-making family: the reference [`MicropriceMaker`] and its [`MmParams`]. The
//! `carry` and `prediction` families slot in as sibling groups.

mod microprice_maker;
mod mm_params;

pub use microprice_maker::*;
pub use mm_params::*;
