use base::{Exec, Level, MonoInstant, Notional, Pxx, Side};
use book::Book;

use crate::features::Features;
use crate::funding::Funding;
use crate::signals::CVD;
use crate::signals::DepthImbalance;
use crate::signals::Fair;
use crate::signals::Micro;
use crate::signals::MultiOfi;
use crate::signals::Vpin;
use crate::stats::CDF;
use crate::stats::Horizon;
use crate::stats::LevelWeights;
use crate::stats::Sigma;
use crate::stats::VolEstimator;

/// One instrument's accumulator bundle, generic over the depth weights `W`, the VPIN
/// classifier `C`, and the σ estimator `E`, so each seam stays open up to here. The families are
/// cloned from the [`Substrate`](super::Substrate)'s prototypes; only the VPIN bucket varies.
pub(super) struct AssetSignals<W, C, E> {
    book: Book,
    cvd: CVD,
    ofi: MultiOfi<W>,
    vpin: Vpin<C>,
    sigma: Sigma<E>,
    funding: Option<Funding>,
}

impl<W, C, E> AssetSignals<W, C, E> {
    const fn cvd(&self) -> &CVD {
        &self.cvd
    }

    fn cvd_mut(&mut self) -> &mut CVD {
        &mut self.cvd
    }

    const fn funding(&self) -> Option<Funding> {
        self.funding
    }

    fn funding_mut(&mut self) -> &mut Option<Funding> {
        &mut self.funding
    }

    fn ofi_mut(&mut self) -> &mut MultiOfi<W> {
        &mut self.ofi
    }

    const fn sigma(&self) -> &Sigma<E> {
        &self.sigma
    }

    fn sigma_mut(&mut self) -> &mut Sigma<E> {
        &mut self.sigma
    }

    const fn vpin(&self) -> &Vpin<C> {
        &self.vpin
    }

    fn vpin_mut(&mut self) -> &mut Vpin<C> {
        &mut self.vpin
    }
}

impl<W, C, E> AssetSignals<W, C, E>
where
    W: LevelWeights,
    C: CDF,
    E: VolEstimator,
{
    pub(super) fn new(weights: W, cdf: C, estimators: [E; 3], levels: u8, bucket: Notional, window: u8) -> Self {
        Self {
            book: Book::new(),
            cvd: CVD::new(),
            ofi: MultiOfi::new(levels, weights),
            vpin: Vpin::new(bucket, window, cdf),
            sigma: Sigma::new(estimators),
            funding: None,
        }
    }

    pub(super) fn book(&self) -> &Book {
        &self.book
    }

    fn book_mut(&mut self) -> &mut Book {
        &mut self.book
    }

    /// Reseed the book and the OFI baseline from a full snapshot.
    pub(super) fn reseed(&mut self, bids: &[Level], asks: &[Level], t: MonoInstant) {
        self.book_mut().apply_snapshot(bids, asks);
        let Self { book, ofi, .. } = self;
        ofi.reseed(book.bids(), book.asks());
        self.sample_vol(t);
    }

    /// Replace the book from a snapshot and diff it against the prior one into OFI.
    pub(super) fn rebook(&mut self, bids: &[Level], asks: &[Level], t: MonoInstant) {
        self.book_mut().apply_snapshot(bids, asks);
        let Self { book, ofi, .. } = self;
        ofi.update(book.bids(), book.asks(), t);
        self.sample_vol(t);
    }

    pub(super) fn touch(&mut self, bid: Option<Level>, ask: Option<Level>, t: MonoInstant) {
        self.book_mut().apply_bbo(bid, ask);
        let Self { book, ofi, .. } = self;
        ofi.update(book.bids(), book.asks(), t);
        self.sample_vol(t);
    }

    pub(super) fn trade(&mut self, aggressor: Side, exec: Exec, t: MonoInstant) {
        self.cvd_mut().update(aggressor, exec.qty(), t);
        self.vpin_mut().update(exec.price(), exec.qty());
    }

    pub(super) fn fund(&mut self, oracle: Pxx, mark: Pxx, rate: i64) {
        *self.funding_mut() = Some(Funding::new(oracle, mark, rate));
    }

    pub(super) fn fair(&self, micro: Option<&Micro>) -> Fair {
        Fair::with_micro(self.book(), micro)
    }

    /// The derived features at `now`; reads the windowed accumulators, hence `&mut`.
    pub(super) fn features(&mut self, depth: &DepthImbalance<W>, now: MonoInstant, window: u64) -> Features {
        Features::default()
            .with_torque(depth.of(self.book()))
            .with_ofi(self.ofi_mut().ofi(now, window))
            .with_cvd(self.cvd().cvd())
            .with_vpin(self.vpin().vpin())
            .with_sigma([
                self.sigma().sigma(Horizon::Quote),
                self.sigma().sigma(Horizon::Risk),
                self.sigma().sigma(Horizon::Carry),
            ])
            .with_funding(self.funding())
    }

    /// Sample σ on the current mid (on mid, not microprice).
    fn sample_vol(&mut self, t: MonoInstant) {
        if let Some(mid) = self.book().mid() {
            self.sigma_mut().update(mid, t);
        }
    }
}
