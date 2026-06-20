//! The HL [`ExecutionSink`] — translate, sign, and enqueue an `OrderPlan` for sending.

use std::collections::HashMap;

use alloy_primitives::Address;
use base::{AssetId, Cloid, WallClock};
use tokio::sync::mpsc::Sender;
use venue::{ExecutionSink, OrderAction, OrderPlan, VenueError};

use crate::agent_wallet::AgentWallet;
use crate::exchange::ExchangeRequest;
use crate::nonce::Nonce;
use crate::translate::translate;

/// The Hyperliquid [`ExecutionSink`]. `submit` runs on the control plane: it translates the plan
/// (HYPERLIQUID §5), reads the wall clock for a strictly-increasing [`Nonce`], **signs** each
/// action (CPU-only — msgpack + keccak + secp256k1), and **enqueues** the ready [`ExchangeRequest`]
/// onto a bounded channel. The async transport task drains the channel and sends over WS `post` /
/// REST (WP-8, needs a live endpoint). Keeping `submit` synchronous puts the only async↔sync seam
/// at the channel: the caller never blocks on I/O and the network send stays fully off the decision
/// path (CLAUDE §5.2). A full channel is backpressure — surfaced as [`VenueError::Transport`], which
/// [RISK](../../docs/RISK.md) reads as connectivity-degraded.
///
/// `venue::OrderPlan` carries no `AssetId`, so the asset is resolved from the plan's order-bearing
/// actions, falling back to a `cloid → AssetId` index the sink builds from every order it places —
/// enough to resolve cancel-only plans, without changing the venue boundary.
pub struct Execution<C: WallClock> {
    wallet: AgentWallet,
    nonce: Nonce,
    clock: C,
    vault: Option<Address>,
    expires_after: Option<u64>,
    egress: Sender<ExchangeRequest>,
    cloid_asset: HashMap<Cloid, AssetId>,
}

impl<C: WallClock> Execution<C> {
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
    pub fn with_vault(mut self, vault: Address) -> Self {
        self.vault = Some(vault);
        self
    }

    /// Resolve the plan's instrument: from an order-bearing action if present, else from the
    /// `cloid → AssetId` index for a cancel-only plan.
    fn resolve_asset(&self, plan: &OrderPlan) -> Option<AssetId> {
        plan.actions.iter().find_map(|action| match action {
            OrderAction::Place(orders) | OrderAction::BatchModify(orders) => {
                orders.first().map(|o| o.asset)
            }
            OrderAction::CancelByCloid(cloids) => {
                cloids.iter().find_map(|c| self.cloid_asset.get(c).copied())
            }
            OrderAction::Cancel(_) => None,
        })
    }

    /// Track each placed/modified cloid's asset and forget cancelled ones, so a later cancel-only
    /// plan still resolves its instrument.
    fn index(&mut self, plan: &OrderPlan) {
        for action in &plan.actions {
            match action {
                OrderAction::Place(orders) | OrderAction::BatchModify(orders) => {
                    for order in orders {
                        self.cloid_asset.insert(order.cloid, order.asset);
                    }
                }
                OrderAction::CancelByCloid(cloids) => {
                    for cloid in cloids {
                        self.cloid_asset.remove(cloid);
                    }
                }
                OrderAction::Cancel(_) => {}
            }
        }
    }
}

impl<C: WallClock> ExecutionSink for Execution<C> {
    fn submit(&mut self, plan: &OrderPlan) -> Result<(), VenueError> {
        if plan.is_empty() {
            return Ok(());
        }
        let asset = self.resolve_asset(plan).ok_or_else(|| {
            VenueError::Rejected("OrderPlan carries no resolvable AssetId".into())
        })?;
        self.index(plan);
        let now = self.clock.now_unix_ms();
        for action in translate(asset, plan) {
            let nonce = self.nonce.next(now);
            let request =
                ExchangeRequest::sign(&self.wallet, action, nonce, self.vault, self.expires_after)
                    .map_err(|e| VenueError::Rejected(e.to_string()))?;
            self.egress
                .try_send(request)
                .map_err(|e| VenueError::Transport(e.to_string()))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use base::{Exec, Pxx, Qty, Side, WallMs};
    use tokio::sync::mpsc;
    use venue::PlaceOrder;

    use super::*;
    use crate::network::Network;

    const KEY: &str = "0x0123456789012345678901234567890123456789012345678901234567890123";
    const BTC: AssetId = AssetId::new(0);

    struct FixedWall(u64);
    impl WallClock for FixedWall {
        fn now_unix_ms(&self) -> WallMs {
            WallMs::new(self.0)
        }
    }

    fn px(v: f64) -> Pxx {
        Pxx::from_mantissa((v * 1e8) as i64)
    }

    fn qty(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    fn place(cloid: u128) -> PlaceOrder {
        PlaceOrder {
            asset: BTC,
            side: Side::Bid,
            exec: Exec::new(px(50000.0), qty(0.001)),
            cloid: Cloid::new(cloid),
            reduce_only: false,
        }
    }

    fn sink(egress: Sender<ExchangeRequest>) -> Execution<FixedWall> {
        Execution::new(
            AgentWallet::from_hex(KEY, Network::Mainnet).unwrap(),
            FixedWall(1_700_000_000_000),
            egress,
        )
    }

    #[test]
    fn submit_signs_and_enqueues_one_request_per_action_at_the_wall_nonce() {
        let (tx, mut rx) = mpsc::channel(8);
        let mut exec = sink(tx);
        let plan = OrderPlan {
            actions: vec![OrderAction::Place(vec![place(1)])],
        };
        exec.submit(&plan).unwrap();
        let request = rx.try_recv().expect("one enqueued request");
        assert_eq!(request.nonce(), 1_700_000_000_000);
        assert!(rx.try_recv().is_err(), "exactly one request");
    }

    #[test]
    fn a_cancel_only_plan_resolves_its_asset_from_a_prior_place() {
        let (tx, mut rx) = mpsc::channel(8);
        let mut exec = sink(tx);
        exec.submit(&OrderPlan {
            actions: vec![OrderAction::Place(vec![place(1)])],
        })
        .unwrap();
        let _ = rx.try_recv(); // drain the place
        // Cancel by cloid only — no order-bearing action; asset must come from the index.
        exec.submit(&OrderPlan {
            actions: vec![OrderAction::CancelByCloid(vec![Cloid::new(1)])],
        })
        .unwrap();
        assert!(
            rx.try_recv().is_ok(),
            "cancel-only plan was signed and enqueued"
        );
    }

    #[test]
    fn an_unknown_cancel_only_plan_is_rejected_not_silently_dropped() {
        let (tx, _rx) = mpsc::channel(8);
        let mut exec = sink(tx);
        let err = exec
            .submit(&OrderPlan {
                actions: vec![OrderAction::CancelByCloid(vec![Cloid::new(99)])],
            })
            .unwrap_err();
        assert!(matches!(err, VenueError::Rejected(_)));
    }

    #[test]
    fn a_full_channel_is_backpressure_not_a_panic() {
        let (tx, _rx) = mpsc::channel(1); // capacity one, never drained
        let mut exec = sink(tx);
        // A plan with two actions (cancel then place) signs two requests; the second can't enqueue.
        let plan = OrderPlan {
            actions: vec![
                OrderAction::CancelByCloid(vec![]),
                OrderAction::Place(vec![place(1)]),
            ],
        };
        let err = exec.submit(&plan).unwrap_err();
        assert!(matches!(err, VenueError::Transport(_)));
    }
}
