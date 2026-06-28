use std::collections::BTreeMap;

use base::{AssetId, Notional, SCALE_DECIMALS};

use crate::signals::Micro;

/// The injected signal parameters (SIGNALS §10 dev/paper priors), with **per-instrument**
/// overrides where calibration varies a parameter across the universe. Today that is the VPIN
/// volume bucket — turnover spans ~50× from majors to alts, so a flat bucket is wrong (per-
/// `AssetId` params, ADR-0005); `vpin_bucket(asset)` resolves the calibrated override or the
/// default. Global priors are accessor-read; fields are private (CONVENTIONS §10).
#[derive(Clone, Debug)]
pub struct SubstrateConfig {
    levels: u8,
    rho: f64,
    default_vpin_bucket: Notional,
    vpin_buckets: BTreeMap<AssetId, Notional>,
    vpin_window: u8,
    halflives: [u64; 3],
    ofi_window: u64,
    // Indexed by `AssetId` (gaps are `None`), the array pattern the per-asset `Fair`/`Features`
    // buffers use — a tick-time lookup is a bounds-checked index, not a tree walk.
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
    pub fn with_vpin_bucket(mut self, asset: AssetId, bucket: Notional) -> Self {
        self.vpin_buckets.insert(asset, bucket);
        self
    }

    /// Set the calibrated Stoikov microprice `g(I)` table for one instrument (SIGNALS §2.3).
    /// Grows the per-asset array to fit (gaps stay `None`); absent, the microprice anchor falls
    /// back to the weighted-mid stand-in.
    pub fn with_microprice(mut self, asset: AssetId, micro: Micro) -> Self {
        let i = asset.index() as usize;
        if self.microprice.len() <= i {
            self.microprice.resize(i + 1, None);
        }
        self.microprice[i] = Some(micro);
        self
    }

    /// Override the depth `L` for the multi-level features.
    pub fn with_levels(mut self, levels: u8) -> Self {
        self.levels = levels;
        self
    }

    /// Override the exponential depth-weight decay `ρ`.
    pub fn with_rho(mut self, rho: f64) -> Self {
        self.rho = rho;
        self
    }

    /// Override the VPIN rolling window `n` (in buckets).
    pub fn with_vpin_window(mut self, window: u8) -> Self {
        self.vpin_window = window;
        self
    }

    /// Override the σ EWMA half-lives (nanoseconds) for `Quote` / `Risk` / `Carry`.
    pub fn with_halflives(mut self, halflives: [u64; 3]) -> Self {
        self.halflives = halflives;
        self
    }

    /// Override the trailing window (nanoseconds) for the multi-level OFI read.
    pub fn with_ofi_window(mut self, window: u64) -> Self {
        self.ofi_window = window;
        self
    }

    /// Depth `L` for the multi-level features.
    pub fn levels(&self) -> u8 {
        self.levels
    }

    /// Exponential depth-weight decay `ρ`.
    pub fn rho(&self) -> f64 {
        self.rho
    }

    /// The VPIN bucket (notional) for `asset` — the calibrated override, else the default.
    pub fn vpin_bucket(&self, asset: AssetId) -> Notional {
        self.vpin_buckets
            .get(&asset)
            .copied()
            .unwrap_or(self.default_vpin_bucket)
    }

    /// The calibrated microprice `g(I)` table for `asset`, or `None` when uncalibrated (the
    /// substrate then anchors on the weighted-mid stand-in).
    pub fn microprice(&self, asset: AssetId) -> Option<&Micro> {
        self.microprice
            .get(asset.index() as usize)
            .and_then(Option::as_ref)
    }

    /// VPIN rolling window in buckets (`n`).
    pub fn vpin_window(&self) -> u8 {
        self.vpin_window
    }

    /// σ EWMA half-lives (nanoseconds) for `Quote` / `Risk` / `Carry`.
    pub fn halflives(&self) -> [u64; 3] {
        self.halflives
    }

    /// Trailing window (nanoseconds) for the multi-level OFI read.
    pub fn ofi_window(&self) -> u64 {
        self.ofi_window
    }
}
