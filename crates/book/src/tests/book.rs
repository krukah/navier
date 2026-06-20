use base::*;

use crate::Book;

fn pxx(v: f64) -> Pxx {
    Pxx::from_mantissa((v * 1e8) as i64)
}

fn lvl(price: f64, qty: f64) -> Level {
    Level::new(pxx(price), Qty::from_mantissa((qty * 1e8) as i64))
}

fn seeded() -> Book {
    let mut book = Book::new();
    book.apply_snapshot(
        &[lvl(99.0, 3.0), lvl(98.0, 5.0), lvl(100.0, 1.0)],
        &[lvl(102.0, 4.0), lvl(101.0, 2.0)],
    );
    book
}

#[test]
fn empty_book_has_no_fair_value() {
    let book = Book::new();
    assert_eq!(book.best_bid(), None);
    assert_eq!(book.mid(), None);
    assert_eq!(book.spread(), None);
    assert_eq!(book.imbalance(), None);
    assert_eq!(book.weighted_mid(), None);
    assert!(!book.is_crossed());
}

#[test]
fn snapshot_sorts_both_sides_best_first() {
    let book = seeded();
    assert_eq!(book.best_bid(), Some(lvl(100.0, 1.0)));
    assert_eq!(book.best_ask(), Some(lvl(101.0, 2.0)));
    assert!(book.bids().windows(2).all(|w| w[0].price() > w[1].price()));
    assert!(book.asks().windows(2).all(|w| w[0].price() < w[1].price()));
    assert!(!book.is_crossed());
}

#[test]
fn mid_and_spread_use_the_touch() {
    let book = seeded();
    assert_eq!(book.mid(), Some(100.5));
    assert_eq!(book.spread(), Some(1.0));
}

#[test]
fn bbo_tightens_the_touch_and_keeps_depth() {
    let mut book = seeded();
    // A new best bid inside the spread, new best ask one level in.
    book.apply_bbo(Some(lvl(100.5, 2.0)), Some(lvl(101.0, 9.0)));
    assert_eq!(book.best_bid(), Some(lvl(100.5, 2.0)));
    assert_eq!(book.best_ask().unwrap().qty().as_f64(), 9.0); // 101 qty refreshed
    // Depth behind the touch survives.
    assert!(book.bids().iter().any(|l| l.price() == pxx(99.0)));
}

#[test]
fn bbo_drops_levels_consumed_above_the_new_best() {
    let mut book = seeded();
    // Best bid fell to 99: the 100 level was consumed.
    book.apply_bbo(Some(lvl(99.0, 3.0)), None);
    assert_eq!(book.best_bid(), Some(lvl(99.0, 3.0)));
    assert!(book.bids().iter().all(|l| l.price() != pxx(100.0)));
    assert!(book.asks().is_empty()); // None empties the side
}

#[test]
fn weighted_mid_matches_the_best_level_identity() {
    let book = seeded();
    let (mid, spread, i) = (
        book.mid().unwrap(),
        book.spread().unwrap(),
        book.imbalance().unwrap(),
    );
    // P_wmid == M + (I − ½)·S, to float tolerance.
    assert!((book.weighted_mid().unwrap() - (mid + (i - 0.5) * spread)).abs() < 1e-9);
}

#[test]
fn balanced_touch_gives_half_imbalance_and_wmid_equals_mid() {
    let mut book = Book::new();
    book.apply_snapshot(&[lvl(100.0, 2.0)], &[lvl(101.0, 2.0)]);
    assert_eq!(book.imbalance(), Some(0.5));
    assert!((book.weighted_mid().unwrap() - book.mid().unwrap()).abs() < 1e-9);
}

#[test]
fn set_inserts_updates_and_removes_in_order() {
    let mut book = seeded();
    // Insert a new best bid.
    book.set(Side::Bid, lvl(100.5, 2.0));
    assert_eq!(book.best_bid(), Some(lvl(100.5, 2.0)));
    // Update existing level size.
    book.set(Side::Bid, lvl(100.0, 9.0));
    assert_eq!(
        book.bids()
            .iter()
            .find(|l| l.price() == pxx(100.0))
            .unwrap()
            .qty()
            .as_f64(),
        9.0
    );
    // Zero size removes the level.
    book.set(Side::Bid, lvl(100.5, 0.0));
    assert!(book.bids().iter().all(|l| l.price() != pxx(100.5)));
    assert!(book.bids().windows(2).all(|w| w[0].price() > w[1].price()));
}

#[test]
fn depth_sums_cumulative_size() {
    let book = seeded();
    // Top two bids: 1.0 + 3.0.
    assert_eq!(book.depth(Side::Bid, 2).as_f64(), 4.0);
    // More than available clamps to the whole side: 1.0 + 3.0 + 5.0.
    assert_eq!(book.depth(Side::Bid, 9).as_f64(), 9.0);
}

#[test]
fn crossed_book_is_detected() {
    let mut book = Book::new();
    book.apply_snapshot(&[lvl(101.0, 1.0)], &[lvl(100.0, 1.0)]);
    assert!(book.is_crossed());
}
