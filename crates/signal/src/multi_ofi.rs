//! Multi-level Order-Flow Imbalance `OFI^(L)` (SIGNALS §4.3, §10).

use std::collections::VecDeque;

use base::{Level, MonoInstant, SCALE_DECIMALS};

use crate::level_weights::LevelWeights;

fn units(mantissa: f64) -> f64 {
    mantissa / 10f64.powi(SCALE_DECIMALS as i32)
}

/// The per-level OFI contribution at one rung (SIGNALS §4.1 rule, extended to deeper levels):
/// a resting level changes by its size delta; a level appearing (book grew) or disappearing
/// (book shrank) at this index contributes `+`/`−` its full size; the ask is mirrored.
fn contribution(prior: Option<&Level>, cur: Option<&Level>, bid: bool) -> i128 {
    let mantissa = match (prior, cur) {
        (Some(p), Some(c)) => {
            let (pp, pq) = (p.price(), p.qty().mantissa() as i128);
            let (cp, cq) = (c.price(), c.qty().mantissa() as i128);
            if cp == pp {
                cq - pq
            } else if (cp > pp) == bid {
                cq // moved aggressive → new queue at this rung
            } else {
                -pq // moved away → queue pulled
            }
        }
        (None, Some(c)) => c.qty().mantissa() as i128, // level appeared (book grew)
        (Some(p), None) => -(p.qty().mantissa() as i128), // level disappeared (book shrank)
        (None, None) => 0,
    };
    if bid { mantissa } else { -mantissa }
}

/// Multi-level Order-Flow Imbalance: `OFI^(L) = Σ_{ℓ=1..L} w_ℓ · e_ℓ`, where `e_ℓ` is the
/// best-level event rule ([`Ofi`](crate::Ofi), SIGNALS §4.1) applied to level `ℓ` **by index**
/// (the Cont et al. multi-level OFI). It reduces exactly to best-level OFI at `L = 1`. The
/// depth-weight family is the injected [`LevelWeights`] seam.
///
/// A mid-book insert/delete shifts indices and can transiently double-count a deeper level
/// (SIGNALS §4.2); this is accepted for v1 — it touches only deeper rungs, is bounded by the
/// decaying weight `w_ℓ`, and the price-impact `β` that consumes OFI is calibrated regardless.
/// Hot-path-only → Python reads its recorded output, never reimplemented (SIGNALS §9.3).
pub struct MultiOfi<W> {
    levels: usize,
    weights: W,
    bids: Vec<Level>,
    asks: Vec<Level>,
    seeded: bool,
    history: VecDeque<(MonoInstant, f64)>,
}

impl<W> MultiOfi<W>
where
    W: LevelWeights,
{
    /// A fresh accumulator over the top `levels` rungs, depth-weighted by `weights`.
    pub fn new(levels: u8, weights: W) -> Self {
        Self {
            levels: levels as usize,
            weights,
            bids: Vec::new(),
            asks: Vec::new(),
            seeded: false,
            history: VecDeque::new(),
        }
    }

    /// Fold one book update: the depth-weighted sum of per-level contributions across the top
    /// `L` rungs of each side. The first update after construction/[`reseed`](MultiOfi::reseed)
    /// only seeds the prior levels (contributes 0).
    pub fn update(&mut self, bids: &[Level], asks: &[Level], t: MonoInstant) {
        let e_n = if self.seeded {
            self.weigh(&self.bids, bids, true) + self.weigh(&self.asks, asks, false)
        } else {
            self.seeded = true;
            0.0
        };
        self.bids = self.top(bids);
        self.asks = self.top(asks);
        self.history.push_back((t, e_n));
    }

    /// `OFI^(L)` over the trailing window `k` (nanoseconds): the sum of contributions with
    /// event time in `(now − k, now]`, pruning aged-out contributions.
    pub fn ofi(&mut self, now: MonoInstant, window: u64) -> f64 {
        let cutoff = now.nanos().saturating_sub(window);
        while matches!(self.history.front(), Some(&(t, _)) if t.nanos() <= cutoff) {
            self.history.pop_front();
        }
        units(self.history.iter().map(|&(_, e)| e).sum())
    }

    /// Re-seed after a gap/resync (SIGNALS §9.1): adopt the next snapshot's top levels as the
    /// new prior and drop the pre-gap window.
    pub fn reseed(&mut self, bids: &[Level], asks: &[Level]) {
        self.bids = self.top(bids);
        self.asks = self.top(asks);
        self.seeded = true;
        self.history.clear();
    }

    fn top(&self, side: &[Level]) -> Vec<Level> {
        side.iter().take(self.levels).copied().collect()
    }

    /// The depth-weighted per-level contribution sum for one side (mantissa-scaled `f64`).
    fn weigh(&self, prior: &[Level], cur: &[Level], bid: bool) -> f64 {
        (0..self.levels)
            .map(|rank| {
                self.weights.weight(rank) * contribution(prior.get(rank), cur.get(rank), bid) as f64
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exp_decay::ExpDecay;
    use base::{Price, Qty};

    fn lvl(px: f64, sz: f64) -> Level {
        Level::new(
            Price::from_mantissa((px * 1e8) as i64),
            Qty::from_mantissa((sz * 1e8) as i64),
        )
    }

    const ALL: u64 = u64::MAX;

    fn multi(levels: u8) -> MultiOfi<ExpDecay> {
        MultiOfi::new(levels, ExpDecay::new(0.5))
    }

    #[test]
    fn reduces_to_best_level_at_l_one() {
        let mut ofi = multi(1);
        ofi.update(&[lvl(100.0, 5.0)], &[lvl(101.0, 3.0)], MonoInstant::new(1)); // seed → 0
        assert!((ofi.ofi(MonoInstant::new(1), ALL) - 0.0).abs() <= 1e-9);
        // Best bid size +3 at the same price ⇒ +3 (w_0 = 1).
        ofi.update(&[lvl(100.0, 8.0)], &[lvl(101.0, 3.0)], MonoInstant::new(2));
        assert!((ofi.ofi(MonoInstant::new(2), ALL) - 3.0).abs() <= 1e-9);
    }

    #[test]
    fn weights_a_deeper_level_change_by_rho() {
        let mut ofi = multi(2); // ρ=0.5 ⇒ w_0=1, w_1=0.5
        ofi.update(
            &[lvl(100.0, 5.0), lvl(99.0, 3.0)],
            &[lvl(101.0, 4.0), lvl(102.0, 6.0)],
            MonoInstant::new(1),
        );
        // Level-2 bid size 3 → 7 (Δ+4), everything else unchanged ⇒ 0.5·4 = 2.0.
        ofi.update(
            &[lvl(100.0, 5.0), lvl(99.0, 7.0)],
            &[lvl(101.0, 4.0), lvl(102.0, 6.0)],
            MonoInstant::new(2),
        );
        assert!((ofi.ofi(MonoInstant::new(2), ALL) - 2.0).abs() <= 1e-9);
    }

    #[test]
    fn a_level_appearing_and_disappearing_contributes_its_size() {
        let mut ofi = multi(2);
        ofi.update(&[lvl(100.0, 5.0)], &[lvl(101.0, 4.0)], MonoInstant::new(1)); // seed, only 1 bid level
        // A second bid level appears ⇒ +3 at rank 1 (w_1=0.5) ⇒ 1.5.
        ofi.update(
            &[lvl(100.0, 5.0), lvl(99.0, 3.0)],
            &[lvl(101.0, 4.0)],
            MonoInstant::new(2),
        );
        assert!((ofi.ofi(MonoInstant::new(2), 1) - 1.5).abs() <= 1e-9);
        // It disappears again ⇒ −3 at rank 1 ⇒ −1.5 over a tight window.
        ofi.update(&[lvl(100.0, 5.0)], &[lvl(101.0, 4.0)], MonoInstant::new(3));
        assert!((ofi.ofi(MonoInstant::new(3), 1) - (-1.5)).abs() <= 1e-9);
    }
}
