//! The engine spin-loop unit: drain ingress → fold the decision pipeline → push egress.

use base::{AssetId, Clock, SignedQty};
use strategy::Strategy;
use venue::{EngineFeedback, MarketEvent};

use crate::pipeline::Pipeline;
use crate::ring::EgressTx;
use crate::ring::FeedbackRx;
use crate::ring::IngressRx;

/// Drives the [`Pipeline`] over the two rings: one [`tick`](Self::tick) drains the
/// ingress ring, folds the batch through the full `book → signal → strategy → allocator → risk →
/// oms → plan` loop at the current engine time, and pushes each per-instrument `OrderPlan` onto
/// the egress ring (the control plane drains it, signs, and sends). This is the spin-loop unit; the
/// pinned busy-spin thread that calls `tick` in a hot loop is runtime glue.
pub struct Spinner<S, K> {
    pipeline: Pipeline<S>,
    clock: K,
}

impl<S, K> Spinner<S, K> {
    const fn clock(&self) -> &K {
        &self.clock
    }

    const fn pipeline(&self) -> &Pipeline<S> {
        &self.pipeline
    }

    fn pipeline_mut(&mut self) -> &mut Pipeline<S> {
        &mut self.pipeline
    }
}

impl<S, K> Spinner<S, K>
where
    S: Strategy,
    K: Clock,
{
    /// Wire the spinner from its decision [`Pipeline`] and the monotonic engine `clock`.
    pub fn new(pipeline: Pipeline<S>, clock: K) -> Self {
        Self { pipeline, clock }
    }

    /// One spin iteration: drain `ingress`, fold the batch through the pipeline at the current
    /// engine time, and push the emitted plans onto `egress`. Returns how many plans were pushed —
    /// a plan dropped because egress is full is **not** counted (backpressure; a lagging action
    /// sender). Allocates a per-tick batch for now (steady-state buffer reuse is later runtime work).
    pub fn tick(&mut self, ingress: &mut IngressRx, feedback: &mut FeedbackRx, egress: &mut EgressTx) -> usize {
        // Drain control-plane feedback first: re-place a dropped order in this same fold,
        // and correct believed inventory from the authoritative poll.
        for feedback in feedback.by_ref() {
            match feedback {
                EngineFeedback::Reject(cloid) => self.pipeline_mut().on_reject(cloid),
                EngineFeedback::Assign(asset, position) => self.pipeline_mut().set_inventory(asset, position),
            }
        }
        let events = ingress.by_ref().collect::<Vec<MarketEvent>>();
        let now = self.clock().now();
        let plans = self.pipeline_mut().on_events(&events, now);
        plans.into_values().filter_map(|plan| egress.push(plan).ok()).count()
    }

    /// The believed inventory position for `asset` (zero if unseen) — for inspection.
    pub fn position(&self, asset: AssetId) -> SignedQty {
        self.pipeline().position(asset)
    }
}
