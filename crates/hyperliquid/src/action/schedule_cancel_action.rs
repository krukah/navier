//! The `scheduleCancel` action — the dead-man's switch (HYPERLIQUID §10).

use serde::Serialize;

/// A `scheduleCancel` action: `{type:"scheduleCancel", time?:<ms>}`. A `time` ≥ 5s out arms the
/// switch (all open orders cancel on trigger); omitting it removes the schedule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScheduleCancelAction {
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    time: Option<u64>,
}

impl ScheduleCancelAction {
    /// Arm the switch to fire at `time` (UTC ms, ≥5s out), or remove it when `None`.
    #[must_use]
    pub fn new(time: Option<u64>) -> Self {
        Self {
            kind: "scheduleCancel",
            time,
        }
    }
}
