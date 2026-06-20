//! A throwaway microprice-centered maker (MARKET_MAKING §5.2) — a placeholder, not the real MM.

use base::*;
use signal::Snapshot;

use crate::framework::IntentBuf;
use crate::framework::QuoteIntent;
use crate::framework::Strategy;
use crate::inventory_view::InventoryView;
use crate::mm::MmParams;

/// A minimal [`Strategy`] that rests a symmetric maker ladder centered on the shared
/// microprice anchor: `levels` rungs per side at `microprice ± (half_spread + i·step)`, each
/// sized `size`, all `Alo` (MARKET_MAKING §5.2). It exists to prove the spin loop emits
/// `OrderPlan`s end-to-end in sim — **it is not calibrated**: no AS/GLFT reservation price, no
/// inventory skew, no adverse-selection widening (it targets flat inventory and quotes
/// symmetrically). The real MM replaces it; the gate/Allocator/OMS see no difference, which is
/// the point of the [`Strategy`] contract.
pub struct MicropriceMaker {
    id: StrategyId,
    assets: Vec<AssetId>,
    params: MmParams,
}

impl MicropriceMaker {
    /// A maker for `assets`, tagged `id`, with ladder `params`.
    pub fn new(id: StrategyId, assets: Vec<AssetId>, params: MmParams) -> Self {
        Self { id, assets, params }
    }
}

impl Strategy for MicropriceMaker {
    type Params = MmParams;

    fn id(&self) -> StrategyId {
        self.id
    }

    fn enabled(&self, asset: AssetId) -> bool {
        self.assets.contains(&asset)
    }

    fn on_features(&mut self, snap: &Snapshot<'_>, _: &InventoryView<'_>, out: &mut IntentBuf) {
        for &asset in &self.assets {
            let Some(micro) = snap.microprice(asset) else {
                continue; // degraded book → no anchor → no quote (the strategy falls back to nothing)
            };
            let anchor = (micro * 1e8) as i64;
            for i in 0..self.params.levels() as i64 {
                let offset =
                    self.params.half_spread().mantissa() + i * self.params.step().mantissa();
                let bid = anchor - offset;
                if bid <= 0 {
                    continue; // degenerate price; risk would veto it anyway
                }
                let size = self.params.size();
                out.push(QuoteIntent::new(
                    self.id(),
                    asset,
                    Side::Bid,
                    Exec::new(Pxx::from_mantissa(bid), size),
                ));
                out.push(QuoteIntent::new(
                    self.id(),
                    asset,
                    Side::Ask,
                    Exec::new(Pxx::from_mantissa(anchor + offset), size),
                ));
            }
        }
    }

    fn target_inventory(&self, _: &Snapshot<'_>, _: AssetId) -> SignedQty {
        SignedQty::zero() // flat anchor — the uncalibrated placeholder takes no inventory view
    }

    fn reload(&mut self, params: MmParams) {
        self.params = params;
    }
}
