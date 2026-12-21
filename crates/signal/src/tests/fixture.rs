use base::{Level, Notional, Pxx, Qty};
use book::Book;

/// Test-literal constructors for the fixed-point types and the shared reference books.
pub(super) struct Fixture;

impl Fixture {
    #[allow(clippy::cast_possible_truncation, reason = "test literals sit far inside i64 at the 1e-8 scale")]
    fn mantissa(v: f64) -> i64 {
        (v * 1e8) as i64
    }

    pub(super) fn px(v: f64) -> Pxx {
        Pxx::from_mantissa(Self::mantissa(v))
    }

    pub(super) fn qty(v: f64) -> Qty {
        Qty::from_mantissa(Self::mantissa(v))
    }

    pub(super) fn usd(v: f64) -> Notional {
        Notional::of(Self::px(v), Self::qty(1.0))
    }

    pub(super) fn lvl(px: f64, sz: f64) -> Level {
        Level::new(Self::px(px), Self::qty(sz))
    }

    /// Best bid 100.0×3, ask 100.5×2, two levels deep: the cross-language fixture's touch.
    pub(super) fn golden() -> Book {
        let mut book = Book::new();
        book.apply_snapshot(
            &[Self::lvl(100.0, 3.0), Self::lvl(99.5, 5.0)],
            &[Self::lvl(100.5, 2.0), Self::lvl(101.0, 4.0)],
        );
        book
    }

    /// The committed fixture's snapshot, three levels per side.
    pub(super) fn reference() -> Book {
        let mut book = Book::new();
        book.apply_snapshot(
            &[Self::lvl(100.0, 3.0), Self::lvl(99.5, 5.0), Self::lvl(99.0, 8.0)],
            &[Self::lvl(100.5, 2.0), Self::lvl(101.0, 4.0), Self::lvl(101.5, 6.0)],
        );
        book
    }
}
