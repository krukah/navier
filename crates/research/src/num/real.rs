//! Integer → `f64` for float math over counts, stamps and fixed-point mantissas.

/// Widen an integer to `f64`. Lossy only past 2^53, far beyond any count or stamp here.
pub(crate) trait Real {
    /// The value as `f64`.
    fn real(self) -> f64;
}

#[allow(clippy::cast_precision_loss)] // counts and ns/ms stamps stay well under 2^53
impl Real for usize {
    fn real(self) -> f64 {
        self as f64
    }
}

#[allow(clippy::cast_precision_loss)] // counts and ns/ms stamps stay well under 2^53
impl Real for u64 {
    fn real(self) -> f64 {
        self as f64
    }
}

#[allow(clippy::cast_precision_loss)] // fixed-point mantissas stay well under 2^53
impl Real for i64 {
    fn real(self) -> f64 {
        self as f64
    }
}
