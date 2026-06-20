//! The `scheduleCancel` dead-man's switch — the arm/refresh policy (HYPERLIQUID §10).

use base::WallMs;

use crate::write::ScheduleCancelAction;

/// HL's floors (HYPERLIQUID §10): a scheduled cancel must be ≥5s in the future, and scheduleCancel
/// operations must be ≥5s apart. Rescheduling does not count against the 10-triggers/UTC-day cap
/// (only actual fires do), so continuous refresh is free of that budget.
const MIN_FUTURE_MS: u64 = 5_000;
const MIN_SPACING_MS: u64 = 5_000;

/// The arm/refresh policy for the `scheduleCancel` dead-man's switch (HYPERLIQUID §10). A liveness
/// task `refresh`es it on a timer; each tick that clears the ≥5s spacing floor yields a fresh
/// [`ScheduleCancelAction`] scheduling all-orders-cancel `lead` ms out. While the process keeps
/// ticking the trigger is pushed forward and never fires; if the process dies, the venue cancels
/// every resting order within ~`lead` ms — the worst-case exposure bound, independent of process
/// health (paired with the read path's ~50s WS ping; the server idles out at 60s).
///
/// Pure policy: the wall clock is read at the edge and passed in, and the produced action is signed
/// and enqueued through the same [`Execution`](crate::Execution) path as any other.
pub struct DeadMansSwitch {
    lead: u64,
    last_op: Option<WallMs>,
}

impl DeadMansSwitch {
    /// A switch scheduling cancellation `lead_ms` ahead — clamped up to the venue's 5s
    /// minimum-future floor.
    pub fn new(lead_ms: u64) -> Self {
        Self {
            lead: lead_ms.max(MIN_FUTURE_MS),
            last_op: None,
        }
    }

    /// Refresh at wall time `now`: arm the cancel `lead` ms out, or `None` when the last operation
    /// was under the 5s spacing floor (skip this tick). The caller signs + enqueues any action.
    pub fn refresh(&mut self, now: WallMs) -> Option<ScheduleCancelAction> {
        self.operate(
            now,
            ScheduleCancelAction::new(Some(now.millis() + self.lead)),
        )
    }

    /// Remove the schedule — e.g. on clean shutdown — if the spacing floor allows it now.
    pub fn disarm(&mut self, now: WallMs) -> Option<ScheduleCancelAction> {
        self.operate(now, ScheduleCancelAction::new(None))
    }

    /// Emit `action` and record the operation, unless the 5s spacing floor blocks it.
    fn operate(
        &mut self,
        now: WallMs,
        action: ScheduleCancelAction,
    ) -> Option<ScheduleCancelAction> {
        let ready = match self.last_op {
            None => true,
            Some(last) => now.millis().saturating_sub(last.millis()) >= MIN_SPACING_MS,
        };
        ready.then(|| {
            self.last_op = Some(now);
            action
        })
    }
}
