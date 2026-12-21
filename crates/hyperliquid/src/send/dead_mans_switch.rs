//! The `scheduleCancel` dead-man's switch — the arm/refresh policy (HYPERLIQUID §10).

use base::WallMs;

use crate::ScheduleCancelAction;

/// HL's floors: a scheduled cancel ≥5s out, operations ≥5s apart. Only fires count against the
/// 10-triggers/day cap, so continuous refresh is free.
const MIN_FUTURE_MS: u64 = 5_000;
const MIN_SPACING_MS: u64 = 5_000;

/// The arm/refresh policy for the `scheduleCancel` dead-man's switch. Each timer tick past the
/// spacing floor re-arms an all-orders cancel `lead` ms out, so it never fires while we live; if the
/// process dies the venue cancels everything within ~`lead` ms. Pure: the caller passes wall time
/// and signs the action through [`Execution`](crate::Execution).
pub struct DeadMansSwitch {
    lead: u64,
    last_op: Option<WallMs>,
}

impl DeadMansSwitch {
    /// A switch scheduling cancellation `lead_ms` ahead, clamped up to the 5s floor.
    #[must_use]
    pub fn new(lead_ms: u64) -> Self {
        Self {
            lead: lead_ms.max(MIN_FUTURE_MS),
            last_op: None,
        }
    }

    /// Re-arm the cancel `lead` ms past `now`, or `None` inside the spacing floor.
    pub fn refresh(&mut self, now: WallMs) -> Option<ScheduleCancelAction> {
        self.operate(now, ScheduleCancelAction::new(Some(now.millis() + self.lead())))
    }

    /// Remove the schedule (clean shutdown), if the spacing floor allows it now.
    pub fn disarm(&mut self, now: WallMs) -> Option<ScheduleCancelAction> {
        self.operate(now, ScheduleCancelAction::new(None))
    }

    fn operate(&mut self, now: WallMs, action: ScheduleCancelAction) -> Option<ScheduleCancelAction> {
        let ready = match self.last_op() {
            None => true,
            Some(last) => now.millis().saturating_sub(last.millis()) >= MIN_SPACING_MS,
        };
        ready.then(|| {
            *self.last_op_mut() = Some(now);
            action
        })
    }

    const fn last_op(&self) -> Option<WallMs> {
        self.last_op
    }

    fn last_op_mut(&mut self) -> &mut Option<WallMs> {
        &mut self.last_op
    }

    const fn lead(&self) -> u64 {
        self.lead
    }
}
