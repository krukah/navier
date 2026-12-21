//! The HL [`ExecutionSink`] — translate, sign, and enqueue an `OrderPlan` for sending.

use std::collections::HashMap;

use alloy_primitives::Address;
use base::{AssetId, Cloid, WallClock};
use tokio::sync::mpsc::Sender;
use venue::{ExecutionSink, OrderAction, OrderPlan, PlaceOrder, VenueError};

use crate::AgentWallet;
use crate::ExchangeRequest;
use crate::L1Action;
use crate::Nonce;
use crate::ScheduleCancelAction;

/// The Hyperliquid [`ExecutionSink`]. `submit` translates the plan, takes a strictly-increasing
/// [`Nonce`], **signs** each action (CPU-only), and **enqueues** it on a bounded channel the async
/// transport drains — so the decision path never blocks on I/O. A full channel is backpressure,
/// surfaced as [`VenueError::Transport`]. Cancel-only plans carry no `AssetId`, so the sink resolves
/// it from a `cloid → AssetId` index of every order it placed.
pub struct Execution<C>
where
    C: WallClock,
{
    wallet: AgentWallet,
    nonce: Nonce,
    clock: C,
    vault: Option<Address>,
    expires_after: Option<u64>,
    egress: Sender<ExchangeRequest>,
    cloid_asset: HashMap<Cloid, AssetId>,
}

impl<C> Execution<C>
where
    C: WallClock,
{
    /// Wire the sink to its agent `wallet`, wall `clock`, and the `egress` channel the transport
    /// drains. No vault and no `expiresAfter` by default (HYPERLIQUID §5).
    pub fn new(wallet: AgentWallet, clock: C, egress: Sender<ExchangeRequest>) -> Self {
        Self {
            wallet,
            nonce: Nonce::new(),
            clock,
            vault: None,
            expires_after: None,
            egress,
            cloid_asset: HashMap::new(),
        }
    }

    /// Act on a sub-account/vault — every action signs with this `vaultAddress` (HYPERLIQUID §5).
    #[must_use]
    pub fn with_vault(mut self, vault: Address) -> Self {
        *self.vault_mut() = Some(vault);
        self
    }

    /// Resolve the plan's instrument: from an order-bearing action if present, else from the
    /// `cloid → AssetId` index for a cancel-only plan.
    fn resolve_asset(&self, plan: &OrderPlan) -> Option<AssetId> {
        plan.actions().iter().find_map(|action| match action {
            OrderAction::Place(orders) | OrderAction::BatchModify(orders) => orders.first().map(PlaceOrder::asset),
            OrderAction::CancelByCloid(cloids) => cloids.iter().find_map(|c| self.cloid_asset().get(c).copied()),
            OrderAction::Cancel(_) => None,
        })
    }

    /// Track each placed/modified cloid's asset and forget cancelled ones, so a later cancel-only
    /// plan still resolves its instrument.
    fn index(&mut self, plan: &OrderPlan) {
        for action in plan.actions() {
            match action {
                OrderAction::Place(orders) | OrderAction::BatchModify(orders) => {
                    for order in orders {
                        self.cloid_asset_mut().insert(order.cloid(), order.asset());
                    }
                }
                OrderAction::CancelByCloid(cloids) => {
                    for cloid in cloids {
                        self.cloid_asset_mut().remove(cloid);
                    }
                }
                OrderAction::Cancel(_) => {}
            }
        }
    }

    /// The single signing path: take the agent's next nonce, sign one L1 action, and enqueue it.
    /// Every action — orders **and** the dead-man's switch — goes through here, so they share one
    /// strictly-increasing nonce cursor per agent (HYPERLIQUID §4.4); two signers would race it.
    fn enqueue(&mut self, action: L1Action, cloids: Vec<Cloid>) -> Result<(), VenueError> {
        let now = self.clock().now_unix_ms();
        let nonce = self.nonce_mut().next(now);
        let request = ExchangeRequest::sign(self.wallet(), action, nonce, self.vault(), self.expires_after(), cloids)
            .map_err(|e| VenueError::Rejected(e.into()))?;
        self.egress()
            .try_send(request)
            .map_err(|e| VenueError::Transport(e.into()))
    }

    /// Sign and enqueue a `scheduleCancel` dead-man's-switch action through the shared signer
    /// (HYPERLIQUID §10). The liveness task refreshes this on a timer; if the process dies the
    /// venue cancels every resting order at the armed time — exposure bounded regardless of health.
    pub fn arm(&mut self, action: ScheduleCancelAction) -> Result<(), VenueError> {
        self.enqueue(L1Action::ScheduleCancel(action), Vec::new())
    }

    /// The cloids an action places/modifies, in wire order — for mapping a per-order rejection in
    /// the post response back to the order the venue refused. Cancels by oid carry none.
    fn action_cloids(action: &OrderAction) -> Vec<Cloid> {
        match action {
            OrderAction::Place(orders) | OrderAction::BatchModify(orders) => {
                orders.iter().map(PlaceOrder::cloid).collect()
            }
            OrderAction::CancelByCloid(cloids) => cloids.clone(),
            OrderAction::Cancel(_) => Vec::new(),
        }
    }

    const fn clock(&self) -> &C {
        &self.clock
    }

    const fn cloid_asset(&self) -> &HashMap<Cloid, AssetId> {
        &self.cloid_asset
    }

    fn cloid_asset_mut(&mut self) -> &mut HashMap<Cloid, AssetId> {
        &mut self.cloid_asset
    }

    const fn egress(&self) -> &Sender<ExchangeRequest> {
        &self.egress
    }

    const fn expires_after(&self) -> Option<u64> {
        self.expires_after
    }

    fn nonce_mut(&mut self) -> &mut Nonce {
        &mut self.nonce
    }

    const fn vault(&self) -> Option<Address> {
        self.vault
    }

    fn vault_mut(&mut self) -> &mut Option<Address> {
        &mut self.vault
    }

    const fn wallet(&self) -> &AgentWallet {
        &self.wallet
    }
}

impl<C> ExecutionSink for Execution<C>
where
    C: WallClock,
{
    fn submit(&mut self, plan: &OrderPlan) -> Result<(), VenueError> {
        if plan.is_empty() {
            return Ok(());
        }
        let asset = self
            .resolve_asset(plan)
            .ok_or_else(|| VenueError::Rejected("OrderPlan carries no resolvable AssetId".into()))?;
        self.index(plan);
        // `translate` maps each venue action 1:1 in order, so zip the L1 actions with their source
        // actions' cloids to carry them onto the signed request (HYPERLIQUID §5).
        L1Action::translate(asset, plan)
            .into_iter()
            .zip(plan.actions().iter().map(Self::action_cloids))
            .try_for_each(|(action, cloids)| self.enqueue(action, cloids))
    }
}
