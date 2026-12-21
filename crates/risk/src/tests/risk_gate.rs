use base::*;

use crate::tests::fixture::Fixture;
use crate::{Limits, RiskGate, Verdict};

#[test]
fn in_band_quotes_pass_unchanged() {
    let (book, verdict) = Fixture::admit(
        vec![Fixture::level(99.5, 1.0, false)],
        vec![Fixture::level(100.5, 1.0, false)],
        SignedQty::zero(),
    );
    assert_eq!(verdict, Verdict::Passed);
    assert_eq!(book.bids()[0].price(), Fixture::px(99.5));
}

#[test]
fn out_of_band_prices_clamp_to_the_edge() {
    // Mark 100, ±1% ⇒ band [99, 101]. Bid at 102 clamps down to 101; ask at 98 up to 99.
    let (book, verdict) = Fixture::admit(
        vec![Fixture::level(102.0, 1.0, false)],
        vec![Fixture::level(98.0, 1.0, false)],
        SignedQty::zero(),
    );
    assert_eq!(verdict, Verdict::Clamped);
    assert_eq!(book.bids()[0].price(), Fixture::px(101.0));
    assert_eq!(book.asks()[0].price(), Fixture::px(99.0));
}

#[test]
fn fat_finger_size_is_clamped_down() {
    // Ample inventory headroom (q_max 100) so only the fat-finger cap binds.
    let limits = Limits::new(100, Fixture::qty(10.0), Fixture::usd(100_000.0), Fixture::qty(100.0));
    let mut book = TargetBook::new(vec![Fixture::level(99.0, 25.0, false)], vec![]);
    let verdict = RiskGate::default().admit(&mut book, SignedQty::zero(), Fixture::px(100.0), &limits);
    assert_eq!(verdict, Verdict::Clamped);
    assert_eq!(book.bids()[0].qty(), Fixture::qty(10.0)); // capped at max_level_qty
}

#[test]
fn inventory_headroom_scales_the_increasing_side() {
    // Long 4, cap 5 ⇒ 1 lot of headroom on the bid (increasing) side; 2 lots requested.
    let (book, verdict) = Fixture::admit(
        vec![Fixture::level(99.0, 1.5, false), Fixture::level(98.0, 0.5, false)],
        vec![],
        SignedQty::new(Side::Bid, Fixture::qty(4.0)),
    );
    assert_eq!(verdict, Verdict::Scaled);
    let total: i64 = book.bids().iter().map(|l| l.qty().mantissa()).sum();
    assert_eq!(total, Fixture::qty(1.0).mantissa()); // scaled to the 1-lot headroom
}

#[test]
fn at_the_hard_cap_the_increasing_side_is_vetoed_but_reducing_survives() {
    // Long 5 (= q_max): bids (increasing) vetoed, asks (reducing) pass.
    let (book, verdict) = Fixture::admit(
        vec![Fixture::level(99.0, 1.0, false)],
        vec![Fixture::level(101.0, 1.0, true)],
        SignedQty::new(Side::Bid, Fixture::qty(5.0)),
    );
    assert_eq!(verdict, Verdict::Vetoed);
    assert!(book.bids().is_empty());
    assert_eq!(book.asks().len(), 1); // reducing side untouched
}

#[test]
fn reduce_only_on_the_increasing_side_is_vetoed() {
    // Flat: a reduce-only bid is a stale sign (nothing to reduce) → vetoed.
    let (book, verdict) = Fixture::admit(vec![Fixture::level(99.0, 1.0, true)], vec![], SignedQty::zero());
    assert_eq!(verdict, Verdict::Vetoed);
    assert!(book.is_empty());
}

#[test]
fn sub_min_notional_levels_are_vetoed() {
    // 0.05 × $100 = $5 < $10 min-notional.
    let (book, verdict) = Fixture::admit(vec![Fixture::level(100.0, 0.05, false)], vec![], SignedQty::zero());
    assert_eq!(verdict, Verdict::Vetoed);
    assert!(book.is_empty());
}
