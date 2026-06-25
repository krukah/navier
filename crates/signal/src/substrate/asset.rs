use base::{MonoInstant, Notional};
use book::Book;

use crate::funding::Funding;
use crate::signals::CVD;
use crate::signals::MultiOfi;
use crate::signals::Vpin;
use crate::stats::CDF;
use crate::stats::LevelWeights;
use crate::stats::Sigma;
use crate::stats::VolEstimator;

/// One instrument's accumulator bundle, generic over the signal policy families it folds
/// through — depth weights `W`, the VPIN bulk-classification distribution `C`, and the σ
/// estimator `E` — so each seam (CONVENTIONS §11) stays open up to here. The families are
/// cloned in from the [`Substrate`](super::Substrate)'s prototypes: they are uniform across the
/// universe (only the VPIN bucket varies per instrument, ADR-0005), so a prototype clone == a
/// fresh build.
pub(super) struct AssetSignals<W, C, E> {
    pub(super) book: Book,
    pub(super) cvd: CVD,
    pub(super) ofi: MultiOfi<W>,
    pub(super) vpin: Vpin<C>,
    pub(super) sigma: Sigma<E>,
    pub(super) funding: Option<Funding>,
}

impl<W, C, E> AssetSignals<W, C, E>
where
    W: LevelWeights,
    C: CDF,
    E: VolEstimator,
{
    pub(super) fn new(
        weights: W,
        cdf: C,
        estimators: [E; 3],
        levels: u8,
        bucket: Notional,
        window: u8,
    ) -> Self {
        Self {
            book: Book::new(),
            cvd: CVD::new(),
            ofi: MultiOfi::new(levels, weights),
            vpin: Vpin::new(bucket, window, cdf),
            sigma: Sigma::new(estimators),
            funding: None,
        }
    }
}

impl<W, C, E> AssetSignals<W, C, E>
where
    E: VolEstimator,
{
    /// Sample σ on the current mid (sampling on mid, not microprice — SIGNALS §6.1).
    pub(super) fn sample_vol(&mut self, t: MonoInstant) {
        if let Some(mid) = self.book.mid() {
            self.sigma.update(mid, t);
        }
    }
}
