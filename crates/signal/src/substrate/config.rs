use std::collections::BTreeMap;

use base::{AssetId, Notional, SCALE_DECIMALS};

use crate::signals::Micro;

/// The injected signal parameters (dev/paper priors), with **per-instrument** overrides where
/// calibration varies across the universe. Today that is the VPIN volume bucket: turnover spans
/// ~50× from majors to alts, so a flat bucket is wrong. `microprice` is indexed by `AssetId`
/// (gaps are `None`) so a tick-time lookup is a bounds-checked index, not a tree walk.
#[derive(Clone, Debug)]
pub struct SubstrateConfig {
    levels: u8,
    rho: f64,
    default_vpin_bucket: Notional,
    vpin_buckets: BTreeMap<AssetId, Notional>,
    vpin_window: u8,
    halflives: [u64; 3],
    ofi_window: u64,
    microprice: Vec<Option<Micro>>,
}

impl Default for SubstrateConfig {
    fn default() -> Self {
        const S: u64 = 1_000_000_000;
        Self {
            levels: 5,
            rho: 0.5,
            default_vpin_bucket: Notional::from_mantissa(50_000 * 10i128.pow(SCALE_DECIMALS)),
            vpin_buckets: BTreeMap::new(),
            vpin_window: 50,
            halflives: [10 * S, 60 * S, 1800 * S],
            ofi_window: 10 * S,
            microprice: Vec::new(),
        }
    }
}

impl SubstrateConfig {
    /// Set the calibrated VPIN bucket (notional) for one instrument (ELO daily/50, per-asset).
    #[must_use]
    pub fn with_vpin_bucket(mut self, asset: AssetId, bucket: Notional) -> Self {
        self.vpin_buckets_mut().insert(asset, bucket);
        self
    }

    /// Set the calibrated Stoikov microprice `g(I)` table for one instrument.
    /// Grows the per-asset array to fit (gaps stay `None`); absent, the microprice anchor falls
    /// back to the weighted-mid stand-in.
    #[must_use]
    pub fn with_microprice(mut self, asset: AssetId, micro: Micro) -> Self {
        let i = asset.index() as usize;
        if self.micro_tables().len() <= i {
            self.micro_tables_mut().resize(i + 1, None);
        }
        self.micro_tables_mut()[i] = Some(micro);
        self
    }

    /// Override the depth `L` for the multi-level features.
    #[must_use]
    pub fn with_levels(mut self, levels: u8) -> Self {
        *self.levels_mut() = levels;
        self
    }

    /// Override the exponential depth-weight decay `ρ`.
    #[must_use]
    pub fn with_rho(mut self, rho: f64) -> Self {
        *self.rho_mut() = rho;
        self
    }

    /// Override the VPIN rolling window `n` (in buckets).
    #[must_use]
    pub fn with_vpin_window(mut self, window: u8) -> Self {
        *self.vpin_window_mut() = window;
        self
    }

    /// Override the σ EWMA half-lives (nanoseconds) for `Quote` / `Risk` / `Carry`.
    #[must_use]
    pub fn with_halflives(mut self, halflives: [u64; 3]) -> Self {
        *self.halflives_mut() = halflives;
        self
    }

    /// Override the trailing window (nanoseconds) for the multi-level OFI read.
    #[must_use]
    pub fn with_ofi_window(mut self, window: u64) -> Self {
        *self.ofi_window_mut() = window;
        self
    }

    /// Depth `L` for the multi-level features.
    #[must_use]
    pub fn levels(&self) -> u8 {
        self.levels
    }

    fn levels_mut(&mut self) -> &mut u8 {
        &mut self.levels
    }

    /// Exponential depth-weight decay `ρ`.
    #[must_use]
    pub fn rho(&self) -> f64 {
        self.rho
    }

    fn rho_mut(&mut self) -> &mut f64 {
        &mut self.rho
    }

    /// The VPIN bucket (notional) for `asset` — the calibrated override, else the default.
    #[must_use]
    pub fn vpin_bucket(&self, asset: AssetId) -> Notional {
        self.vpin_buckets()
            .get(&asset)
            .copied()
            .unwrap_or(self.default_vpin_bucket())
    }

    /// The calibrated microprice `g(I)` table for `asset`, or `None` when uncalibrated (the
    /// substrate then anchors on the weighted-mid stand-in).
    pub fn microprice(&self, asset: AssetId) -> Option<&Micro> {
        self.micro_tables().get(asset.index() as usize).and_then(Option::as_ref)
    }

    const fn micro_tables(&self) -> &[Option<Micro>] {
        self.microprice.as_slice()
    }

    fn micro_tables_mut(&mut self) -> &mut Vec<Option<Micro>> {
        &mut self.microprice
    }

    /// VPIN rolling window in buckets (`n`).
    #[must_use]
    pub fn vpin_window(&self) -> u8 {
        self.vpin_window
    }

    fn vpin_window_mut(&mut self) -> &mut u8 {
        &mut self.vpin_window
    }

    /// σ EWMA half-lives (nanoseconds) for `Quote` / `Risk` / `Carry`.
    #[must_use]
    pub fn halflives(&self) -> [u64; 3] {
        self.halflives
    }

    fn halflives_mut(&mut self) -> &mut [u64; 3] {
        &mut self.halflives
    }

    /// Trailing window (nanoseconds) for the multi-level OFI read.
    #[must_use]
    pub fn ofi_window(&self) -> u64 {
        self.ofi_window
    }

    fn ofi_window_mut(&mut self) -> &mut u64 {
        &mut self.ofi_window
    }

    const fn default_vpin_bucket(&self) -> Notional {
        self.default_vpin_bucket
    }

    const fn vpin_buckets(&self) -> &BTreeMap<AssetId, Notional> {
        &self.vpin_buckets
    }

    fn vpin_buckets_mut(&mut self) -> &mut BTreeMap<AssetId, Notional> {
        &mut self.vpin_buckets
    }
}
