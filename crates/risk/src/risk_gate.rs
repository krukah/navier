//! The mandatory pre-trade gate over the composed target book (RISK §1–3).

use base::*;

use crate::limits::Limits;
use crate::verdict::Verdict;

/// The fixed-point scale (`10^SCALE_DECIMALS`) shared by `Price`/`Qty`/`Notional` mantissas.
fn scale() -> i128 {
    10i128.pow(SCALE_DECIMALS)
}

/// The mandatory pre-trade gate between strategy composition and the OMS (RISK §1): every
/// level of the composed target book passes through it, nothing bypasses it. It applies the
/// per-level sanity checks (§2) and the per-instrument inventory cap (§3.1), clamping prices
/// and sizes, scaling the risk-increasing side under headroom, and vetoing what cannot be
/// made safe — in place, returning the most severe [`Verdict`] applied.
///
/// Pure and deterministic: same `(target, position, mark, limits)` → same result (RISK §1).
/// It takes the position as a plain [`SignedQty`] and `mark` as a [`Price`] (supplied by the
/// engine) rather than a strategy-side inventory view, since `risk` depends only on `base` +
/// `signal`. Scope: per-instrument §2 + §3.1. Aggregate gross/net/leverage scaling (§3.2–3.3,
/// needs account equity + per-asset marks) and the posture state machine / kill switch
/// (§5–6) land as their own steps.
#[derive(Clone, Copy, Debug, Default)]
pub struct RiskGate;

impl RiskGate {
    /// Gate one instrument's composed target book against `limits`, given current signed
    /// `position` and venue `mark`. Mutates `target` in place; returns the book's verdict.
    pub fn admit(
        &self,
        target: &mut TargetBook,
        position: SignedQty,
        mark: Price,
        limits: &Limits,
    ) -> Verdict {
        let mut verdict = Verdict::Passed;
        let bids = gate_side(
            target.bids(),
            Side::Bid,
            position,
            mark,
            limits,
            &mut verdict,
        );
        let asks = gate_side(
            target.asks(),
            Side::Ask,
            position,
            mark,
            limits,
            &mut verdict,
        );
        *target = TargetBook::new(bids, asks);
        verdict
    }
}

/// Whether a level on `side` increases `|position|` if it fills — the risk-increasing side
/// (RISK §3.1). A flat position increases on both sides.
fn is_increasing(side: Side, position: SignedQty) -> bool {
    position.side().is_none_or(|leaning| leaning == side)
}

/// Clamp a price inward to the mark-relative sanity band (RISK §2.1): a bid above the band
/// top or an ask below the band bottom is pulled to the edge; deep quotes on the safe side
/// pass (they are an inventory question, §3, not a price hazard).
fn clamp_price(
    price: Price,
    side: Side,
    mark: Price,
    limits: &Limits,
    verdict: &mut Verdict,
) -> Price {
    let bps = limits.price_band_bps() as i128;
    let m = mark.mantissa() as i128;
    let hi = (m * (10_000 + bps) / 10_000) as i64;
    let lo = (m * (10_000 - bps) / 10_000) as i64;
    let edge = match side {
        Side::Bid if price.mantissa() > hi => hi,
        Side::Ask if price.mantissa() < lo => lo,
        _ => return price,
    };
    verdict.bump(Verdict::Clamped);
    Price::from_mantissa(edge)
}

/// Clamp a level size to the per-level fat-finger caps (RISK §2.2): the absolute lot cap and
/// the notional cap (`floor(max_notional / price)`), whichever binds.
fn clamp_qty(qty: Qty, price: Price, limits: &Limits, verdict: &mut Verdict) -> Qty {
    let by_notional =
        (limits.max_level_notional().mantissa() * scale() / price.mantissa() as i128) as i64;
    let capped = qty
        .mantissa()
        .min(limits.max_level_qty().mantissa())
        .min(by_notional);
    if capped < qty.mantissa() {
        verdict.bump(Verdict::Clamped);
    }
    Qty::from_mantissa(capped)
}

/// Gate one side: per-level clamps, then the inventory headroom cap on the risk-increasing
/// side, then drop any sub-`$10` residue. Reduce-only levels on the increasing side are a
/// stale sign and are vetoed (RISK §2.4 rule 1).
fn gate_side(
    levels: &[TargetLevel],
    side: Side,
    position: SignedQty,
    mark: Price,
    limits: &Limits,
    verdict: &mut Verdict,
) -> Vec<TargetLevel> {
    let increasing = is_increasing(side, position);
    let mut gated: Vec<TargetLevel> = Vec::new();
    for level in levels {
        if increasing && level.is_reduce_only() {
            verdict.bump(Verdict::Vetoed);
            continue;
        }
        let price = clamp_price(level.price(), side, mark, limits, verdict);
        let qty = clamp_qty(level.qty(), price, limits, verdict);
        gated.push(TargetLevel::new(price, qty, level.is_reduce_only()));
    }
    if increasing {
        apply_inventory_cap(&mut gated, position, limits, verdict);
    }
    gated
        .into_iter()
        .filter(|level| {
            let ok = level.notional() >= MIN_NOTIONAL_USD;
            if !ok {
                verdict.bump(Verdict::Vetoed);
            }
            ok
        })
        .collect()
}

/// Bound the risk-increasing side so worst-case post-fill `|q|` (every level fills) stays
/// within `q_max` (RISK §3.1): no headroom ⇒ veto the side; over headroom ⇒ scale all its
/// sizes proportionally, preserving the Allocator's shape.
fn apply_inventory_cap(
    levels: &mut Vec<TargetLevel>,
    position: SignedQty,
    limits: &Limits,
    verdict: &mut Verdict,
) {
    let headroom = limits.q_max().mantissa() - position.magnitude().mantissa();
    if headroom <= 0 {
        if !levels.is_empty() {
            verdict.bump(Verdict::Vetoed);
            levels.clear();
        }
        return;
    }
    let sum: i64 = levels.iter().map(|l| l.qty().mantissa()).sum();
    if sum > headroom {
        verdict.bump(Verdict::Scaled);
        for level in levels.iter_mut() {
            let scaled = (level.qty().mantissa() as i128 * headroom as i128 / sum as i128) as i64;
            *level = TargetLevel::new(
                level.price(),
                Qty::from_mantissa(scaled),
                level.is_reduce_only(),
            );
        }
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
        let verdict = RiskGate.admit(&mut book, position, px(100.0), &limits());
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
        let verdict = RiskGate.admit(&mut book, SignedQty::zero(), px(100.0), &limits);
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
