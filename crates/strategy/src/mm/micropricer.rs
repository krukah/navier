//! A microprice-centered maker with linear inventory skew — the
//! simple always-works MM baseline ahead of full GLFT.

use base::*;
use signal::Snapshot;

use crate::framework::IntentBuf;
use crate::framework::QuoteIntent;
use crate::framework::Strategy;
use crate::inventory_view::InventoryView;
use crate::mm::MmParams;

/// A [`Strategy`] resting a maker ladder on the inventory-skewed reservation price
/// `r = microprice − skew·q`: `rungs` per side at `r ± (half + i·step)`, each sized `size`, all
/// `Alo`. **Not yet calibrated**: the skew is linear, not GLFT's `q·σ·c2`, and there is no
/// adverse-selection widening; full GLFT replaces it behind the same [`Strategy`] contract.
pub struct MicroPricer {
    id: StrategyId,
    assets: Vec<AssetId>,
    params: MmParams,
}

impl MicroPricer {
    /// A maker for `assets`, tagged `id`, with ladder `params`.
    #[must_use]
    pub fn new(id: StrategyId, assets: Vec<AssetId>, params: MmParams) -> Self {
        Self { id, assets, params }
    }

    /// A price in units as a fixed-point mantissa, truncating sub-mantissa precision.
    fn mantissa(price: f64) -> i64 {
        (price * 1e8) as i64
    }

    const fn assets(&self) -> &[AssetId] {
        self.assets.as_slice()
    }

    const fn params(&self) -> MmParams {
        self.params
    }

    fn params_mut(&mut self) -> &mut MmParams {
        &mut self.params
    }
}

impl Strategy for MicroPricer {
    type Params = MmParams;

    fn id(&self) -> StrategyId {
        self.id
    }

    fn enabled(&self, asset: AssetId) -> bool {
        self.assets().contains(&asset)
    }

    fn on_features(&mut self, snap: &Snapshot<'_>, inv: &InventoryView<'_>, out: &mut IntentBuf) {
        for &asset in self.assets() {
            let Some(micro) = snap.microprice(asset) else {
                continue; // degraded book → no anchor → no quote (the strategy falls back to nothing)
            };
            // Lean the whole ladder against inventory: r = microprice − skew·q. q<0 (short) lifts r
            // so bids buy back harder; q>0 (long) drops r so asks sell harder.
            let q = inv.position(asset).as_f64();
            let r = micro - self.params().skew().as_f64() * q;
            let anchor = Self::mantissa(r);
            'rungs: for i in 0..i64::from(self.params().rungs()) {
                let offset = self.params().half().mantissa() + i * self.params().step().mantissa();
                let bid = anchor - offset;
                let ask = anchor + offset;
                // degenerate price; risk would veto it anyway
                if bid <= 0 {
                    continue 'rungs;
                }
                let size = self.params().size();
                out.push(QuoteIntent::new(self.id(), asset, Side::Bid, Exec::new(Pxx::from_mantissa(bid), size)));
                out.push(QuoteIntent::new(self.id(), asset, Side::Ask, Exec::new(Pxx::from_mantissa(ask), size)));
            }
        }
    }

    fn target_inventory(&self, _: &Snapshot<'_>, _: AssetId) -> SignedQty {
        SignedQty::zero() // flat anchor — the uncalibrated placeholder takes no inventory view
    }

    fn reload(&mut self, params: MmParams) {
        *self.params_mut() = params;
    }
}
