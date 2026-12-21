//! The `Strategy` trait — the pure local rule.

use base::*;
use signal::Snapshot;

use crate::framework::IntentBuf;
use crate::inventory_view::InventoryView;

/// The pure local rule mapping `(Snapshot, InventoryView, Params)` to a desired exposure and
/// [`QuoteIntent`](crate::QuoteIntent)s, identical in live, sim, and research. A strategy
/// **reaches nothing** but its inputs, is **allocation-free** in `on_features`, and emits
/// tick/lot-valid newtypes. `&mut self` is only for private, deterministic accumulator state.
pub trait Strategy {
    /// Hot-reloadable parameters, calibrated in research and injected.
    type Params: Clone;

    /// This strategy's stable attribution id.
    fn id(&self) -> StrategyId;

    /// Whether the strategy is active for `asset` — enablement is per `(StrategyId, AssetId)`
    /// and config-driven.
    fn enabled(&self, asset: AssetId) -> bool;

    /// The local rule: pure in `(snap, inv, self.params)`. No I/O, no allocation, no clock
    /// except `snap.t_engine()`; writes desired quotes into `out`.
    fn on_features(&mut self, snap: &Snapshot<'_>, inv: &InventoryView<'_>, out: &mut IntentBuf);

    /// The signed exposure this strategy wants for `asset`, independent of its quote ladder.
    /// The Allocator sums these across strategies into one net target inventory.
    fn target_inventory(&self, snap: &Snapshot<'_>, asset: AssetId) -> SignedQty;

    /// Swap in a validated `Params` set at a tick boundary. Implementors carry
    /// their own params, so the swap is theirs to apply.
    fn reload(&mut self, params: Self::Params);
}
