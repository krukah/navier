//! A microprice-centered maker with linear inventory skew (MARKET_MAKING §1.2, §5.2) — the
//! simple always-works MM baseline ahead of full GLFT.

use base::*;
use signal::Snapshot;

use crate::framework::IntentBuf;
use crate::framework::QuoteIntent;
use crate::framework::Strategy;
use crate::inventory_view::InventoryView;
use crate::mm::MmParams;

/// A [`Strategy`] that rests a maker ladder centered on the inventory-skewed reservation price
/// `r = microprice − skew·q`: `rungs` per side at `r ± (half + i·step)`, each sized
/// `size`, all `Alo` (MARKET_MAKING §1.2, §5.2). The skew leans quotes to mean-revert inventory
/// (`skew = 0` recovers the symmetric ladder). It is **not yet calibrated**: the skew is linear,
/// not the GLFT `q·σ·c2` form, and there is no adverse-selection widening. Full GLFT replaces the
/// linear skew/fixed spread; the gate/Allocator/OMS see no difference, which is the point of the
/// [`Strategy`] contract.
pub struct MicroPricer {
    id: StrategyId,
    assets: Vec<AssetId>,
    params: MmParams,
}

impl MicroPricer {
    /// A maker for `assets`, tagged `id`, with ladder `params`.
    pub fn new(id: StrategyId, assets: Vec<AssetId>, params: MmParams) -> Self {
        Self { id, assets, params }
    }
}

impl Strategy for MicroPricer {
    type Params = MmParams;

    fn id(&self) -> StrategyId {
        self.id
    }

    fn enabled(&self, asset: AssetId) -> bool {
        self.assets.contains(&asset)
    }

    fn on_features(&mut self, snap: &Snapshot<'_>, inv: &InventoryView<'_>, out: &mut IntentBuf) {
        for &asset in &self.assets {
            let Some(micro) = snap.microprice(asset) else {
                continue; // degraded book → no anchor → no quote (the strategy falls back to nothing)
            };
            // Lean the whole ladder against inventory: r = microprice − skew·q. q<0 (short) lifts r
            // so bids buy back harder; q>0 (long) drops r so asks sell harder (MARKET_MAKING §1.2).
            let q = inv.position(asset).as_f64();
            let r = micro - self.params.skew().as_f64() * q;
            let anchor = (r * 1e8) as i64;
            'rungs: for i in 0..self.params.rungs() as i64 {
                let offset = self.params.half().mantissa() + i * self.params.step().mantissa();
                let bid = anchor - offset;
                let ask = anchor + offset;
                // degenerate price; risk would veto it anyway
                if bid <= 0 {
                    continue 'rungs;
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
                    Exec::new(Pxx::from_mantissa(ask), size),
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
