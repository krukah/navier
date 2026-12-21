use base::*;

use crate::Book;

/// Builders for test books from literal prices and sizes.
pub(crate) struct Fixture;

impl Fixture {
    /// A price from a literal, parsed exactly.
    pub(crate) fn pxx(v: f64) -> Pxx {
        Pxx::from_decimal_str(&v.to_string()).unwrap()
    }

    /// A level at `price` for `qty`.
    pub(crate) fn lvl(price: f64, qty: f64) -> Level {
        Level::new(Self::pxx(price), Qty::from_decimal_str(&qty.to_string()).unwrap())
    }

    /// Three bids around 99 and two asks around 101.5, unsorted.
    pub(crate) fn seeded() -> Book {
        let mut book = Book::new();
        book.apply_snapshot(
            &[Self::lvl(99.0, 3.0), Self::lvl(98.0, 5.0), Self::lvl(100.0, 1.0)],
            &[Self::lvl(102.0, 4.0), Self::lvl(101.0, 2.0)],
        );
        book
    }
}
