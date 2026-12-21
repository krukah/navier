//! Multi-level Order-Flow Imbalance `OFI^(L)`.

use std::collections::VecDeque;

use base::{Level, MonoInstant};

use crate::units::Units;

use crate::stats::LevelWeights;

/// Multi-level OFI `Σ_{ℓ=1..L} w_ℓ · e_ℓ`: the [`Ofi`](crate::Ofi) event rule applied to each
/// level **by index**, weighted through the [`LevelWeights`] seam; exactly best-level OFI at
/// `L = 1`. A mid-book insert/delete can transiently double-count a deeper rung, accepted since
/// `w_ℓ` decays and `β` is calibrated regardless. Python reads its recorded output.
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
        let e_n = if self.seeded() {
            self.weigh(self.bids(), bids, true) + self.weigh(self.asks(), asks, false)
        } else {
            *self.seeded_mut() = true;
            0.0
        };
        *self.bids_mut() = self.top(bids);
        *self.asks_mut() = self.top(asks);
        self.history_mut().push_back((t, e_n));
    }

    /// `OFI^(L)` over the trailing window `k` (nanoseconds): the sum of contributions with
    /// event time in `(now − k, now]`, pruning aged-out contributions.
    pub fn ofi(&mut self, now: MonoInstant, window: u64) -> f64 {
        let cutoff = now.nanos().saturating_sub(window);
        while matches!(self.history().front(), Some(&(t, _)) if t.nanos() <= cutoff) {
            self.history_mut().pop_front();
        }
        self.history().iter().map(|&(_, e)| e).sum()
    }

    /// Re-seed after a gap/resync: adopt the next snapshot's top levels as the
    /// new prior and drop the pre-gap window.
    pub fn reseed(&mut self, bids: &[Level], asks: &[Level]) {
        *self.bids_mut() = self.top(bids);
        *self.asks_mut() = self.top(asks);
        *self.seeded_mut() = true;
        self.history_mut().clear();
    }

    fn top(&self, side: &[Level]) -> Vec<Level> {
        side.iter().take(self.levels()).copied().collect()
    }

    /// The depth-weighted per-level contribution sum for one side, in units.
    fn weigh(&self, prior: &[Level], cur: &[Level], bid: bool) -> f64 {
        (0..self.levels())
            .map(|rank| self.weights().weight(rank) * Self::contribution(prior.get(rank), cur.get(rank), bid).units())
            .sum()
    }

    /// One rung's contribution: a resting level moves by its size delta, a level appearing or
    /// disappearing at this index adds or removes its full size; the ask is mirrored.
    fn contribution(prior: Option<&Level>, cur: Option<&Level>, bid: bool) -> i128 {
        let mantissa = match (prior, cur) {
            (Some(p), Some(c)) => {
                let (pp, pq) = (p.price(), i128::from(p.qty().mantissa()));
                let (cp, cq) = (c.price(), i128::from(c.qty().mantissa()));
                if cp == pp {
                    cq - pq
                } else if (cp > pp) == bid {
                    cq // moved aggressive → new queue at this rung
                } else {
                    -pq // moved away → queue pulled
                }
            }
            (None, Some(c)) => i128::from(c.qty().mantissa()),
            (Some(p), None) => -i128::from(p.qty().mantissa()),
            (None, None) => 0,
        };
        if bid { mantissa } else { -mantissa }
    }

    const fn asks(&self) -> &[Level] {
        self.asks.as_slice()
    }

    fn asks_mut(&mut self) -> &mut Vec<Level> {
        &mut self.asks
    }

    const fn bids(&self) -> &[Level] {
        self.bids.as_slice()
    }

    fn bids_mut(&mut self) -> &mut Vec<Level> {
        &mut self.bids
    }

    const fn history(&self) -> &VecDeque<(MonoInstant, f64)> {
        &self.history
    }

    fn history_mut(&mut self) -> &mut VecDeque<(MonoInstant, f64)> {
        &mut self.history
    }

    const fn levels(&self) -> usize {
        self.levels
    }

    const fn seeded(&self) -> bool {
        self.seeded
    }

    fn seeded_mut(&mut self) -> &mut bool {
        &mut self.seeded
    }

    const fn weights(&self) -> &W {
        &self.weights
    }
}
