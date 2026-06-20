//! A throwaway microprice-centered maker (MARKET_MAKING §5.2) — a placeholder, not the real MM.

use base::*;
use signal::FeatureSnapshot;

use crate::intent_buf::IntentBuf;
use crate::inventory_view::InventoryView;
use crate::mm_params::MmParams;
use crate::quote_intent::QuoteIntent;
use crate::strategy::Strategy;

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

    fn on_features(
        &mut self,
        snap: &FeatureSnapshot<'_>,
        _: &InventoryView<'_>,
        out: &mut IntentBuf,
    ) {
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
                    Exec::new(Price::from_mantissa(bid), size),
                ));
                out.push(QuoteIntent::new(
                    self.id(),
                    asset,
                    Side::Ask,
                    Exec::new(Price::from_mantissa(anchor + offset), size),
                ));
            }
        }
    }

    fn target_inventory(&self, _: &FeatureSnapshot<'_>, _: AssetId) -> SignedQty {
        SignedQty::zero() // flat anchor — the uncalibrated placeholder takes no inventory view
    }

    fn reload(&mut self, params: MmParams) {
        self.params = params;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use book::Book;
    use signal::Fair;

    const BTC: AssetId = AssetId::new(0);

    fn px(v: f64) -> Price {
        Price::from_mantissa((v * 1e8) as i64)
    }

    fn qty(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    fn lvl(price: f64, size: f64) -> Level {
        Level::new(px(price), qty(size))
    }

    fn maker() -> MicropriceMaker {
        // 2 rungs/side, $1 to the touch, $1 step, 0.5 size.
        MicropriceMaker::new(
            StrategyId::new(1),
            vec![BTC],
            MmParams::new(px(1.0), px(1.0), 2, qty(0.5)),
        )
    }

    #[test]
    fn rests_a_symmetric_ladder_around_the_microprice() {
        let mut book = Book::new();
        book.apply_snapshot(&[lvl(100.0, 1.0)], &[lvl(100.0, 1.0)]); // balanced ⇒ microprice 100.0
        let fair = [Fair::from_book(&book)];
        let snap = FeatureSnapshot::new(&fair, MonoInstant::new(0));
        let inv = InventoryView::new(&[]);
        let mut out = IntentBuf::new();
        maker().on_features(&snap, &inv, &mut out);

        // 2 rungs per side → 4 intents; bids at 99 and 98, asks at 101 and 102.
        assert_eq!(out.len(), 4);
        let bids: Vec<_> = out
            .iter()
            .filter(|q| q.side() == Side::Bid)
            .map(|q| q.price())
            .collect();
        let asks: Vec<_> = out
            .iter()
            .filter(|q| q.side() == Side::Ask)
            .map(|q| q.price())
            .collect();
        assert_eq!(bids, [px(99.0), px(98.0)]);
        assert_eq!(asks, [px(101.0), px(102.0)]);
        assert!(out.iter().all(|q| q.is_maker_only() && q.qty() == qty(0.5)));
    }

    #[test]
    fn a_degraded_book_yields_no_quotes() {
        let fair = [Fair::from_book(&Book::new())]; // empty book ⇒ no microprice
        let snap = FeatureSnapshot::new(&fair, MonoInstant::new(0));
        let mut out = IntentBuf::new();
        maker().on_features(&snap, &InventoryView::new(&[]), &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn quotes_only_enabled_assets() {
        let maker = maker();
        assert!(maker.enabled(BTC));
        assert!(!maker.enabled(AssetId::new(9)));
    }
}
