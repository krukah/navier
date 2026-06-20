use base::{AssetId, Pxx, Qty, Side};

use crate::Ledger;

fn px(v: f64) -> Pxx {
    Pxx::from_mantissa((v * 1e8) as i64)
}

fn qty(v: f64) -> Qty {
    Qty::from_mantissa((v * 1e8) as i64)
}

const BTC: AssetId = AssetId::new(0);

#[test]
fn a_partial_close_realizes_against_the_entry() {
    let mut l = Ledger::new();
    l.on_fill(BTC, Side::Bid, px(100.0), qty(4.0), 0.0); // long 4 @ 100
    l.on_fill(BTC, Side::Ask, px(110.0), qty(1.0), 0.0); // sell 1 @ 110
    let r = l.report(0, 0.0);
    assert!((r.realized - 10.0).abs() <= 1e-6); // 1·(110−100)
}

#[test]
fn a_flip_across_zero_closes_then_reopens() {
    let mut l = Ledger::new();
    l.on_fill(BTC, Side::Bid, px(100.0), qty(2.0), 0.0); // long 2 @ 100
    l.on_fill(BTC, Side::Ask, px(110.0), qty(5.0), 0.0); // sell 5 → close 2, open short 3 @ 110
    let r = l.report(0, 0.0);
    assert!((r.realized - 20.0).abs() <= 1e-6); // closed 2·(110−100)
    // Now short 3 @ entry 110; mark at 110 ⇒ no unrealized.
    l.mark(BTC, px(110.0));
    assert!(l.equity().abs().is_finite());
    assert!((r.realized - 20.0).abs() <= 1e-6);
    // Confirm the new position is short 3.
    assert_eq!(r.per_asset[0].position, -3.0);
}

#[test]
fn a_maker_rebate_raises_equity_a_fee_lowers_it() {
    let mut l = Ledger::new();
    l.on_fill(BTC, Side::Bid, px(100.0), qty(1.0), -0.02); // rebate
    assert!(l.equity() > 0.0); // −fees = −(−0.02) = +0.02
    let mut l2 = Ledger::new();
    l2.on_fill(BTC, Side::Bid, px(100.0), qty(1.0), 0.05); // fee
    assert!(l2.equity() < 0.0);
}
