//! One decoded journal frame: kind tag, schema version, and raw payload bytes.

/// One decoded frame: the kind [`tag`](Frame::tag), its `schema_version`, and the raw
/// payload bytes (decoded by the per-kind type, e.g. [`crate::TradeRecord`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    tag: u8,
    version: u8,
    payload: Vec<u8>,
}

impl Frame {
    pub(crate) fn new(tag: u8, version: u8, payload: Vec<u8>) -> Self {
        Self { tag, version, payload }
    }

    /// The event-kind tag (see [`kind`](crate::kind)).
    #[must_use]
    pub fn tag(&self) -> u8 {
        self.tag
    }

    /// The payload schema version for this kind.
    #[must_use]
    pub fn version(&self) -> u8 {
        self.version
    }

    /// The raw payload bytes.
    #[must_use]
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
}
