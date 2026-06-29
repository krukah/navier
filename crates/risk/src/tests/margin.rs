use crate::{AccountMargin, MarginBands, MarginGuard, Posture};

fn guard() -> MarginGuard {
    MarginGuard::default()
}

#[test]
fn ratio_is_maintenance_over_account_value() {
    assert_eq!(AccountMargin::new(1000.0, 0.0).ratio(), 0.0); // flat: no margin owed
    assert!((AccountMargin::new(1000.0, 500.0).ratio() - 0.5).abs() < 1e-12);
    assert_eq!(AccountMargin::new(0.0, 500.0).ratio(), f64::INFINITY); // underwater
}

#[test]
fn bands_escalate_with_ratio() {
    let g = guard(); // widen 0.5, halt 0.7, kill 0.85
    assert_eq!(g.assess(AccountMargin::new(1000.0, 100.0)), Posture::Normal);
    assert_eq!(g.assess(AccountMargin::new(1000.0, 550.0)), Posture::Widen);
    assert_eq!(g.assess(AccountMargin::new(1000.0, 720.0)), Posture::Halt);
    assert_eq!(g.assess(AccountMargin::new(1000.0, 900.0)), Posture::Kill);
    // Past the wall (account value gone) → Kill.
    assert_eq!(g.assess(AccountMargin::new(0.0, 10.0)), Posture::Kill);
}

#[test]
fn escalate_never_downgrades() {
    let g = guard();
    let healthy = AccountMargin::new(1000.0, 50.0); // Normal on its own
    // A pre-existing Halt (e.g. from connectivity) is not relaxed by healthy margin.
    assert_eq!(g.escalate(Posture::Halt, healthy), Posture::Halt);
    // But poor margin escalates a Normal posture.
    assert_eq!(
        g.escalate(Posture::Normal, AccountMargin::new(1000.0, 900.0)),
        Posture::Kill
    );
}

#[test]
fn custom_policy_swaps_the_curve() {
    // A stricter policy that kills earlier composes via the same seam.
    let g = MarginGuard::new(MarginBands::new(0.2, 0.3, 0.4));
    assert_eq!(g.assess(AccountMargin::new(1000.0, 350.0)), Posture::Halt);
}
