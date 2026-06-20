//! The `Strategy` trait — the pure local rule (FRAMEWORK §3).

use base::*;
use signal::Snapshot;

use crate::framework::IntentBuf;
use crate::inventory_view::InventoryView;

/// A first-class, self-contained strategy: the pure local rule mapping `(Snapshot,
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
    fn on_features(&mut self, snap: &Snapshot<'_>, inv: &InventoryView<'_>, out: &mut IntentBuf);

    /// The signed exposure this strategy wants for `asset`, independent of its quote ladder.
    /// The Allocator sums these across strategies into one net target inventory (FRAMEWORK §4).
    fn target_inventory(&self, snap: &Snapshot<'_>, asset: AssetId) -> SignedQty;

    /// Swap in a validated `Params` set at a tick boundary (FRAMEWORK §6). Implementors carry
    /// their own params, so the swap is theirs to apply.
    fn reload(&mut self, params: Self::Params);
}
