use base::{MonoInstant, Side};

use crate::Ledger;
use crate::tests::fixture::Fx;

#[test]
fn a_partial_close_realizes_against_the_entry() {
    let mut l = Ledger::new();
    l.on_fill(Fx::BTC, Side::Bid, Fx::px(100.0), Fx::qty(4.0), 0.0); // long 4 @ 100
    l.on_fill(Fx::BTC, Side::Ask, Fx::px(110.0), Fx::qty(1.0), 0.0); // sell 1 @ 110
    let r = l.report(0, 0.0);
    assert!((r.realized() - 10.0).abs() <= 1e-6); // 1·(110−100)
}

#[test]
fn a_flip_across_zero_closes_then_reopens() {
    let mut l = Ledger::new();
    l.on_fill(Fx::BTC, Side::Bid, Fx::px(100.0), Fx::qty(2.0), 0.0); // long 2 @ 100
    l.on_fill(Fx::BTC, Side::Ask, Fx::px(110.0), Fx::qty(5.0), 0.0); // sell 5 → close 2, open short 3 @ 110
    let r = l.report(0, 0.0);
    assert!((r.realized() - 20.0).abs() <= 1e-6); // closed 2·(110−100)
    // Now short 3 @ entry 110; mark at 110 ⇒ no unrealized.
    l.mark(Fx::BTC, Fx::px(110.0));
    assert!(l.equity().abs().is_finite());
    assert!((r.realized() - 20.0).abs() <= 1e-6);
    // Confirm the new position is short 3.
    assert_eq!(r.per_asset()[0].position(), -3.0);
}

#[test]
fn a_maker_rebate_raises_equity_a_fee_lowers_it() {
    let mut l = Ledger::new();
    l.on_fill(Fx::BTC, Side::Bid, Fx::px(100.0), Fx::qty(1.0), -0.02); // rebate
    assert!(l.equity() > 0.0); // −fees = −(−0.02) = +0.02
    let mut l2 = Ledger::new();
    l2.on_fill(Fx::BTC, Side::Bid, Fx::px(100.0), Fx::qty(1.0), 0.05); // fee
    assert!(l2.equity() < 0.0);
}

#[test]
fn funding_accrues_once_per_hour_not_per_event() {
    let mut l = Ledger::new();
    l.on_fill(Fx::BTC, Side::Bid, Fx::px(100.0), Fx::qty(10.0), 0.0); // long 10
    // Two ctxs in the same hour bucket ⇒ a single accrual.
    l.accrue_funding(Fx::BTC, Fx::px(100.0), 1_250, MonoInstant::new(1_000));
    l.accrue_funding(Fx::BTC, Fx::px(100.0), 1_250, MonoInstant::new(2_000));
    let once = l.report(0, 0.0).funding();
    // A third ctx in the next hour ⇒ a second accrual.
    l.accrue_funding(Fx::BTC, Fx::px(100.0), 1_250, MonoInstant::new(Ledger::HOUR_NS + 5));
    let twice = l.report(0, 0.0).funding();
    assert!((twice - 2.0 * once).abs() <= 1e-9);
    assert!(once < 0.0); // long pays when F > 0
}

#[test]
fn liquidates_when_mark_blows_through_the_floor() {
    // Long 1 BTC @ 100k on $2500 collateral (≈40x). MMF(50)=0.01 → maintenance = 0.01·notional.
    let mut l = Ledger::with_collateral(2_500.0);
    l.on_fill(Fx::BTC, Side::Bid, Fx::px(100_000.0), Fx::qty(1.0), 0.0);
    l.mark(Fx::BTC, Fx::px(100_000.0));
    // Healthy at entry: account_value 2500 ≫ maintenance 1000.
    assert!(!l.is_liquidatable(&Fx::margin()));
    // Mark drops 3% → uPnL −3000, account_value −500 < maintenance (0.01·97k≈970): liquidatable.
    l.mark(Fx::BTC, Fx::px(97_000.0));
    assert!(l.is_liquidatable(&Fx::margin()));
    assert!(l.liquidate());
    assert!(l.liquidated());
    // Flattened: no open position, loss realized, nothing left to liquidate.
    assert_eq!(l.report(0, 0.0).per_asset()[0].position(), 0.0);
    assert!(!l.liquidate());
}

#[test]
fn flat_account_is_never_liquidatable() {
    let l = Ledger::with_collateral(1.0);
    assert!(!l.is_liquidatable(&Fx::margin()));
}
