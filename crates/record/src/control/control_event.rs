//! A control-plane state transition worth recording.

/// A control-plane state transition worth recording so sim/post-mortem
/// know when we were blind or defensive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlEvent {
    /// A venue connection came up.
    Connected,
    /// A venue connection dropped.
    Disconnected,
    /// Channels were re-subscribed after a (re)connect.
    Resubscribed,
    /// State was re-seeded from snapshots/info queries.
    Resynced,
    /// The `scheduleCancel` dead-man's switch fired.
    ScheduleCancelFired,
    /// The rate-limit governor throttled sending.
    RateLimited,
}

impl ControlEvent {
    /// The on-disk code.
    #[must_use]
    pub fn code(self) -> u8 {
        match self {
            ControlEvent::Connected => 0,
            ControlEvent::Disconnected => 1,
            ControlEvent::Resubscribed => 2,
            ControlEvent::Resynced => 3,
            ControlEvent::ScheduleCancelFired => 4,
            ControlEvent::RateLimited => 5,
        }
    }

    /// Decode from the on-disk code.
    #[must_use]
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(ControlEvent::Connected),
            1 => Some(ControlEvent::Disconnected),
            2 => Some(ControlEvent::Resubscribed),
            3 => Some(ControlEvent::Resynced),
            4 => Some(ControlEvent::ScheduleCancelFired),
            5 => Some(ControlEvent::RateLimited),
            _ => None,
        }
    }
}
