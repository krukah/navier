//! The `Strategy` trait — the pure local rule (FRAMEWORK §3).

use base::*;
use signal::FeatureSnapshot;

use crate::intent_buf::IntentBuf;
use crate::inventory_view::InventoryView;

/// A first-class, self-contained strategy: the pure local rule mapping `(FeatureSnapshot,
/// InventoryView, Params)` to a desired exposure and a set of [`QuoteIntent`](crate::QuoteIntent)s
/// (FRAMEWORK §3). Like a CFR node update, it is identical in live, sim, and research — that
/// identity is what makes a backtest believable (ADR-0003).
///
/// The three hard rules (FRAMEWORK §1): a strategy **reaches nothing** — no venue, OMS, risk,
/// or other strategy, only the read-only snapshot/inventory and its own params; it is
/// **allocation-free** in `on_features` (it appends into the reused `out` buffer); and it
/// emits tick/lot-valid `base` newtypes, converting any internal `f64` before the intent
/// leaves. `&mut self` exists only for private accumulator state (an EWMA, a hysteresis
/// latch), which must stay deterministic in the event stream and never reach outward.
pub trait Strategy {
    /// Hot-reloadable parameters, calibrated in research and injected (FRAMEWORK §6).
    type Params: Clone;

    /// This strategy's stable attribution id.
    fn id(&self) -> StrategyId;

    /// Whether the strategy is active for `asset` — enablement is per `(StrategyId, AssetId)`
    /// and config-driven (FRAMEWORK §5).
    fn enabled(&self, asset: AssetId) -> bool;

    /// The local rule: pure in `(snap, inv, self.params)`. No I/O, no allocation, no clock
    /// except `snap.t_engine()`; writes desired quotes into `out` (FRAMEWORK §3.1).
    fn on_features(
        &mut self,
        snap: &FeatureSnapshot<'_>,
        inv: &InventoryView<'_>,
        out: &mut IntentBuf,
    );

    /// The signed exposure this strategy wants for `asset`, independent of its quote ladder.
    /// The Allocator sums these across strategies into one net target inventory (FRAMEWORK §4).
    fn target_inventory(&self, snap: &FeatureSnapshot<'_>, asset: AssetId) -> SignedQty;

    /// Swap in a validated `Params` set at a tick boundary (FRAMEWORK §6). Implementors carry
    /// their own params, so the swap is theirs to apply.
    fn reload(&mut self, params: Self::Params);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::QuoteIntent;
    use book::Book;
    use signal::Fair;

    const ASSET: AssetId = AssetId::new(0);

    /// A throwaway strategy proving the trait composes with the substrate: it rests one
    /// maker bid at the microprice and targets flat inventory. Not a real MM (that is the
    /// Phase-3 reference quoter); just enough to exercise the contract.
    struct AnchorQuoter {
        size: Qty,
    }

    impl Strategy for AnchorQuoter {
        type Params = ();

        fn id(&self) -> StrategyId {
            StrategyId::new(7)
        }

        fn enabled(&self, _: AssetId) -> bool {
            true
        }

        fn on_features(
            &mut self,
            snap: &FeatureSnapshot<'_>,
            _: &InventoryView<'_>,
            out: &mut IntentBuf,
        ) {
            if let Some(micro) = snap.microprice(ASSET) {
                let price = Price::from_mantissa((micro * 1e8) as i64);
                out.push(QuoteIntent::new(
                    self.id(),
                    ASSET,
                    Side::Bid,
                    Exec::new(price, self.size),
                ));
            }
        }

        fn target_inventory(&self, _: &FeatureSnapshot<'_>, _: AssetId) -> SignedQty {
            SignedQty::zero()
        }

        fn reload(&mut self, _: ()) {}
    }

    fn lvl(px: f64, sz: f64) -> Level {
        Level::new(
            Price::from_mantissa((px * 1e8) as i64),
            Qty::from_mantissa((sz * 1e8) as i64),
        )
    }

    #[test]
    fn strategy_quotes_around_the_snapshot_microprice() {
        let mut book = Book::new();
        book.apply_snapshot(&[lvl(100.0, 3.0)], &[lvl(100.5, 2.0)]);
        let fair = [Fair::from_book(&book)];
        let snap = FeatureSnapshot::new(&fair, MonoInstant::new(1));
        let inv = InventoryView::new(&[]);
        let mut out = IntentBuf::new();

        let mut quoter = AnchorQuoter {
            size: Qty::from_mantissa(100_000_000),
        };
        quoter.on_features(&snap, &inv, &mut out);

        assert_eq!(out.len(), 1);
        let intent = out.iter().next().unwrap();
        // Microprice of the seed book is 100.3 (0.6·100.5 + 0.4·100.0).
        assert_eq!(intent.price(), Price::from_mantissa(10_030_000_000));
        assert!(intent.is_maker_only());
        assert_eq!(quoter.target_inventory(&snap, ASSET), SignedQty::zero());
    }
}
