//! The mandatory pre-trade gate — a fold over composable checks (RISK §1–3).

use base::*;

use crate::fat_finger::FatFinger;
use crate::inventory_cap::InventoryCap;
use crate::limits::Limits;
use crate::min_notional::MinNotional;
use crate::price_band::PriceBand;
use crate::reduce_only::ReduceOnly;
use crate::risk_check::RiskCheck;
use crate::risk_context::RiskContext;
use crate::verdict::Verdict;

/// The mandatory pre-trade gate between strategy composition and the OMS (RISK §1): every
/// level of the composed target book passes through it, nothing bypasses it. It is a **fold
/// over a pipeline of [`RiskCheck`]s** — the default pipeline is price-band → fat-finger →
/// reduce-only → inventory-cap → min-notional (RISK §2–3), applied to each side in order, and
/// a new check (drawdown, leverage, toxicity widening) is added by extending the pipeline, not
/// by editing the gate. Returns the most severe [`Verdict`] any check applied.
///
/// Pure and deterministic: same `(target, position, mark, limits)` → same result (RISK §1).
/// Position is a plain [`SignedQty`] and `mark` a [`Price`] (supplied by the engine) since
/// `risk` depends only on `base` + `signal`. Aggregate gross/net/leverage scaling
/// (§3.2–3.3) and the posture/kill state machine (§5–6) land as their own checks/steps.
pub struct RiskGate {
    checks: Vec<Box<dyn RiskCheck>>,
}

impl Default for RiskGate {
    fn default() -> Self {
        Self::new(vec![
            Box::new(PriceBand),
            Box::new(FatFinger),
            Box::new(ReduceOnly),
            Box::new(InventoryCap),
            Box::new(MinNotional),
        ])
    }
}

impl RiskGate {
    /// A gate running `checks` in order (per side). Use [`RiskGate::default`] for the standard
    /// pipeline.
    pub fn new(checks: Vec<Box<dyn RiskCheck>>) -> Self {
        Self { checks }
    }

    /// Gate one instrument's composed target book against `limits`, given current signed
    /// `position` and venue `mark`. Mutates `target` in place; returns the book's verdict.
    pub fn admit(
        &self,
        target: &mut TargetBook,
        position: SignedQty,
        mark: Price,
        limits: &Limits,
    ) -> Verdict {
        let ctx = RiskContext::new(position, mark, *limits);
        let mut bids = target.bids().to_vec();
        let mut asks = target.asks().to_vec();
        let mut verdict = Verdict::Passed;
        for check in &self.checks {
            verdict.bump(check.check(&mut bids, Side::Bid, &ctx));
            verdict.bump(check.check(&mut asks, Side::Ask, &ctx));
        }
        *target = TargetBook::new(bids, asks);
        verdict
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(v: f64) -> Price {
        Price::from_mantissa((v * 1e8) as i64)
    }

    fn qty(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    fn usd(v: f64) -> Notional {
        Notional::of(px(v), qty(1.0))
    }

    fn level(price: f64, size: f64, reduce_only: bool) -> TargetLevel {
        TargetLevel::new(px(price), qty(size), reduce_only)
    }

    fn limits() -> Limits {
        // ±1% band, ≤10 lots/level, ≤$100k/level, hard |q| cap 5.
        Limits::new(100, qty(10.0), usd(100_000.0), qty(5.0))
    }

    fn admit(
        bids: Vec<TargetLevel>,
        asks: Vec<TargetLevel>,
        position: SignedQty,
    ) -> (TargetBook, Verdict) {
        let mut book = TargetBook::new(bids, asks);
        let verdict = RiskGate::default().admit(&mut book, position, px(100.0), &limits());
        (book, verdict)
    }

    #[test]
    fn in_band_quotes_pass_unchanged() {
        let (book, verdict) = admit(
            vec![level(99.5, 1.0, false)],
            vec![level(100.5, 1.0, false)],
            SignedQty::zero(),
        );
        assert_eq!(verdict, Verdict::Passed);
        assert_eq!(book.bids()[0].price(), px(99.5));
    }

    #[test]
    fn out_of_band_prices_clamp_to_the_edge() {
        // Mark 100, ±1% ⇒ band [99, 101]. Bid at 102 clamps down to 101; ask at 98 up to 99.
        let (book, verdict) = admit(
            vec![level(102.0, 1.0, false)],
            vec![level(98.0, 1.0, false)],
            SignedQty::zero(),
        );
        assert_eq!(verdict, Verdict::Clamped);
        assert_eq!(book.bids()[0].price(), px(101.0));
        assert_eq!(book.asks()[0].price(), px(99.0));
    }

    #[test]
    fn fat_finger_size_is_clamped_down() {
        // Ample inventory headroom (q_max 100) so only the fat-finger cap binds.
        let limits = Limits::new(100, qty(10.0), usd(100_000.0), qty(100.0));
        let mut book = TargetBook::new(vec![level(99.0, 25.0, false)], vec![]);
        let verdict = RiskGate::default().admit(&mut book, SignedQty::zero(), px(100.0), &limits);
        assert_eq!(verdict, Verdict::Clamped);
        assert_eq!(book.bids()[0].qty(), qty(10.0)); // capped at max_level_qty
    }

    #[test]
    fn inventory_headroom_scales_the_increasing_side() {
        // Long 4, cap 5 ⇒ 1 lot of headroom on the bid (increasing) side; 2 lots requested.
        let (book, verdict) = admit(
            vec![level(99.0, 1.5, false), level(98.0, 0.5, false)],
            vec![],
            SignedQty::new(Side::Bid, qty(4.0)),
        );
        assert_eq!(verdict, Verdict::Scaled);
        let total: i64 = book.bids().iter().map(|l| l.qty().mantissa()).sum();
        assert_eq!(total, qty(1.0).mantissa()); // scaled to the 1-lot headroom
    }

    #[test]
    fn at_the_hard_cap_the_increasing_side_is_vetoed_but_reducing_survives() {
        // Long 5 (= q_max): bids (increasing) vetoed, asks (reducing) pass.
        let (book, verdict) = admit(
            vec![level(99.0, 1.0, false)],
            vec![level(101.0, 1.0, true)],
            SignedQty::new(Side::Bid, qty(5.0)),
        );
        assert_eq!(verdict, Verdict::Vetoed);
        assert!(book.bids().is_empty());
        assert_eq!(book.asks().len(), 1); // reducing side untouched
    }

    #[test]
    fn reduce_only_on_the_increasing_side_is_vetoed() {
        // Flat: a reduce-only bid is a stale sign (nothing to reduce) → vetoed.
        let (book, verdict) = admit(vec![level(99.0, 1.0, true)], vec![], SignedQty::zero());
        assert_eq!(verdict, Verdict::Vetoed);
        assert!(book.is_empty());
    }

    #[test]
    fn sub_min_notional_levels_are_vetoed() {
        // 0.05 × $100 = $5 < $10 min-notional.
        let (book, verdict) = admit(vec![level(100.0, 0.05, false)], vec![], SignedQty::zero());
        assert_eq!(verdict, Verdict::Vetoed);
        assert!(book.is_empty());
    }
}
