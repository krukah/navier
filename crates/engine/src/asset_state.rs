//! Per-instrument engine state: the book, latest mark, and believed inventory.

use base::*;
use book::Book;
use strategy::Inventory;

/// The engine's per-instrument hot state (RUNTIME §3 steps 2–4): the reconstructed [`Book`],
/// the latest venue **mark** (from funding/asset-ctx, the risk price-sanity reference — never
/// the oracle, never the mid), and the believed [`Inventory`] updated from own-fill loopback.
#[derive(Default)]
pub(crate) struct AssetState {
    pub(crate) book: Book,
    pub(crate) mark: Option<Price>,
    pub(crate) inventory: Inventory,
}

impl AssetState {
    /// Fold one own fill into the inventory: a buy adds, a sell subtracts (RUNTIME §3 step 4).
    /// Average-entry/PnL tracking arrives with reconciliation; this maintains the signed
    /// position the strategies and risk gate read.
    pub(crate) fn apply_fill(&mut self, side: Side, qty: Qty) {
        let signed = if side.is_buy() {
            qty.mantissa()
        } else {
            -qty.mantissa()
        };
        let position = SignedQty::from_mantissa(self.inventory.position().mantissa() + signed);
        self.inventory = Inventory::new(position, self.inventory.avg_entry());
    }
}
