use base::{AssetId, Exec, ManualClock, Pxx, Side, SignedQty, StrategyId};
use oms::Oms;
use risk::Limits;
use signal::Snapshot;
use strategy::{Budget, IntentBuf, InventoryView, QuoteIntent, Strategy};

use super::fixture::Fixture;
use crate::{Pipeline, Spinner};

/// A throwaway maker resting one bid and one ask a dollar off the microprice, enough to prove the
/// wiring carries intents through to an `OrderPlan`.
pub(super) struct PairQuoter;

impl PairQuoter {
    pub(super) const ASSET: AssetId = AssetId::new(0);
}

impl Strategy for PairQuoter {
    type Params = ();

    fn id(&self) -> StrategyId {
        StrategyId::new(1)
    }

    fn enabled(&self, _: AssetId) -> bool {
        true
    }

    fn on_features(&mut self, snap: &Snapshot<'_>, _: &InventoryView<'_>, out: &mut IntentBuf) {
        if let Some(micro) = snap.microprice(Self::ASSET) {
            let bid = Pxx::from_mantissa(Fixture::mantissa(micro) - 100_000_000);
            let ask = Pxx::from_mantissa(Fixture::mantissa(micro) + 100_000_000);
            out.push(QuoteIntent::new(self.id(), Self::ASSET, Side::Bid, Exec::new(bid, Fixture::qty(1.0))));
            out.push(QuoteIntent::new(self.id(), Self::ASSET, Side::Ask, Exec::new(ask, Fixture::qty(1.0))));
        }
    }

    fn target_inventory(&self, _: &Snapshot<'_>, _: AssetId) -> SignedQty {
        SignedQty::zero()
    }

    fn reload(&mut self, (): ()) {}
}

impl Pipeline<PairQuoter> {
    pub(super) fn paired() -> Self {
        let budget = Budget::new(8, Fixture::usd(1_000_000.0));
        let limits = Limits::new(500, Fixture::qty(100.0), Fixture::usd(1_000_000.0), Fixture::qty(100.0));
        Pipeline::new(vec![PairQuoter], budget, limits, Oms::new(Fixture::px(0.01), Fixture::qty(0.001)))
    }
}

impl Spinner<PairQuoter, ManualClock> {
    pub(super) fn paired() -> Self {
        Spinner::new(Pipeline::paired(), ManualClock::new(0))
    }
}
