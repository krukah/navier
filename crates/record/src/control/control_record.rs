//! A recorded control-plane transition ([`kind::CONTROL`](crate::kind::CONTROL)).

use crate::control::ControlEvent;
use crate::journal::Reader;
use crate::journal::Writer;
use crate::stamps::Stamps;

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
    #[must_use]
    pub fn new(stamps: Stamps, event: ControlEvent) -> Self {
        Self { stamps, event }
    }

    /// The three clocks.
    #[must_use]
    pub fn stamps(&self) -> Stamps {
        self.stamps
    }

    /// The control transition.
    #[must_use]
    pub fn event(&self) -> ControlEvent {
        self.event
    }

    /// Encode to the payload body.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        Writer::new(&mut buf).stamps(self.stamps()).u8(self.event().code());
        buf
    }

    /// Decode from a payload body.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            stamps: r.stamps()?,
            event: ControlEvent::from_code(r.u8()?)?,
        })
    }
}
