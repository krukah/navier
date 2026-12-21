use base::*;

use crate::Book;
use crate::tests::fixture::Fixture;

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
    let book = Fixture::seeded();
    assert_eq!(book.best_bid(), Some(Fixture::lvl(100.0, 1.0)));
    assert_eq!(book.best_ask(), Some(Fixture::lvl(101.0, 2.0)));
    assert!(book.bids().windows(2).all(|w| w[0].price() > w[1].price()));
    assert!(book.asks().windows(2).all(|w| w[0].price() < w[1].price()));
    assert!(!book.is_crossed());
}

#[test]
fn mid_and_spread_use_the_touch() {
    let book = Fixture::seeded();
    assert_eq!(book.mid(), Some(100.5));
    assert_eq!(book.spread(), Some(1.0));
}

#[test]
fn bbo_tightens_the_touch_and_keeps_depth() {
    let mut book = Fixture::seeded();
    // A new best bid inside the spread, new best ask one level in.
    book.apply_bbo(Some(Fixture::lvl(100.5, 2.0)), Some(Fixture::lvl(101.0, 9.0)));
    assert_eq!(book.best_bid(), Some(Fixture::lvl(100.5, 2.0)));
    assert_eq!(book.best_ask().unwrap().qty().as_f64(), 9.0); // 101 qty refreshed
    // Depth behind the touch survives.
    assert!(book.bids().iter().any(|l| l.price() == Fixture::pxx(99.0)));
}

#[test]
fn bbo_drops_levels_consumed_above_the_new_best() {
    let mut book = Fixture::seeded();
    // Best bid fell to 99: the 100 level was consumed.
    book.apply_bbo(Some(Fixture::lvl(99.0, 3.0)), None);
    assert_eq!(book.best_bid(), Some(Fixture::lvl(99.0, 3.0)));
    assert!(book.bids().iter().all(|l| l.price() != Fixture::pxx(100.0)));
    assert!(book.asks().is_empty()); // None empties the side
}

#[test]
fn weighted_mid_matches_the_best_level_identity() {
    let book = Fixture::seeded();
    let (mid, spread, i) = (book.mid().unwrap(), book.spread().unwrap(), book.imbalance().unwrap());
    // P_wmid == M + (I − ½)·S, to float tolerance.
    assert!((book.weighted_mid().unwrap() - (mid + (i - 0.5) * spread)).abs() < 1e-9);
}

#[test]
fn balanced_touch_gives_half_imbalance_and_wmid_equals_mid() {
    let mut book = Book::new();
    book.apply_snapshot(&[Fixture::lvl(100.0, 2.0)], &[Fixture::lvl(101.0, 2.0)]);
    assert_eq!(book.imbalance(), Some(0.5));
    assert!((book.weighted_mid().unwrap() - book.mid().unwrap()).abs() < 1e-9);
}

#[test]
fn set_inserts_updates_and_removes_in_order() {
    let mut book = Fixture::seeded();
    // Insert a new best bid.
    book.set(Side::Bid, Fixture::lvl(100.5, 2.0));
    assert_eq!(book.best_bid(), Some(Fixture::lvl(100.5, 2.0)));
    // Update existing level size.
    book.set(Side::Bid, Fixture::lvl(100.0, 9.0));
    assert_eq!(
        book.bids()
            .iter()
            .find(|l| l.price() == Fixture::pxx(100.0))
            .unwrap()
            .qty()
            .as_f64(),
        9.0
    );
    // Zero size removes the level.
    book.set(Side::Bid, Fixture::lvl(100.5, 0.0));
    assert!(book.bids().iter().all(|l| l.price() != Fixture::pxx(100.5)));
    assert!(book.bids().windows(2).all(|w| w[0].price() > w[1].price()));
}

#[test]
fn depth_sums_cumulative_size() {
    let book = Fixture::seeded();
    // Top two bids: 1.0 + 3.0.
    assert_eq!(book.depth(Side::Bid, 2).as_f64(), 4.0);
    // More than available clamps to the whole side: 1.0 + 3.0 + 5.0.
    assert_eq!(book.depth(Side::Bid, 9).as_f64(), 9.0);
}

#[test]
fn crossed_book_is_detected() {
    let mut book = Book::new();
    book.apply_snapshot(&[Fixture::lvl(101.0, 1.0)], &[Fixture::lvl(100.0, 1.0)]);
    assert!(book.is_crossed());
}
