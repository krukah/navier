//! Multi-level Order-Flow Imbalance `OFI^(L)` (SIGNALS §4.3, §10).

use std::collections::VecDeque;

use base::{Level, MonoInstant, SCALE_DECIMALS};

use crate::stats::LevelWeights;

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
