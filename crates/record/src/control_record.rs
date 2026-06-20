//! A recorded control-plane transition ([`kind::CONTROL`](crate::kind::CONTROL)).

use crate::control_event::ControlEvent;
use crate::reader::Reader;
use crate::stamps::Stamps;
use crate::writer::Writer;

/// A recorded control-plane transition ([`kind::CONTROL`](crate::kind::CONTROL)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlRecord {
    stamps: Stamps,
    event: ControlEvent,
}

impl ControlRecord {
    /// Payload schema version.
    pub const SCHEMA_VERSION: u8 = 1;

    /// A control record.
    pub fn new(stamps: Stamps, event: ControlEvent) -> Self {
        Self { stamps, event }
    }

    /// The three clocks.
    pub fn stamps(&self) -> Stamps {
        self.stamps
    }

    /// The control transition.
    pub fn event(&self) -> ControlEvent {
        self.event
    }

    /// Encode to the payload body.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf)
            .stamps(self.stamps())
            .u8(self.event().code());
        buf
    }

    /// Decode from a payload body.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            stamps: r.stamps()?,
            event: ControlEvent::from_code(r.u8()?)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::{MonoInstant, WallMs};

    fn stamps() -> Stamps {
        Stamps::new(
            MonoInstant::new(42),
            WallMs::new(1_700_000_000_001),
            Some(WallMs::new(1_700_000_000_000)),
        )
    }

    #[test]
    fn control_round_trips() {
        let r = ControlRecord::new(stamps(), ControlEvent::ScheduleCancelFired);
        assert_eq!(ControlRecord::decode(&r.encode()), Some(r));
    }
}
