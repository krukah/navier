//! Numeric conversions and presentation rounding the research reports share. Each lossy cast
//! lives behind one named method so the intent is stated once, not at every call site.

mod real;
mod round;
mod whole;

pub(crate) use real::*;
pub(crate) use round::*;
pub(crate) use whole::*;
