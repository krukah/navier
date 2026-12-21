//! `f64` → integer, truncating toward zero: bin indices, nanosecond spans, axis labels.

/// Truncate a float to an integer. Saturates at the type's bounds and maps `NaN` to 0.
pub(crate) trait Whole {
    /// Truncated to a non-negative index (negatives clamp to 0).
    fn index(self) -> usize;
    /// Truncated to a signed integer.
    fn whole(self) -> i64;
}

impl Whole for f64 {
    fn index(self) -> usize {
        self as usize
    }

    fn whole(self) -> i64 {
        self as i64
    }
}
