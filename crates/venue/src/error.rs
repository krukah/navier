//! Venue-layer error type. Implementations map their own failures (WS/REST/signing for HL;
//! never-fails for sim) into this enum, keeping the underlying error as its source.

use std::error::Error;

/// Errors a venue implementation may surface when accepting an `OrderPlan` or sourcing data.
#[derive(thiserror::Error, Debug)]
pub enum VenueError {
    /// The venue rejected an action (rate limit, validation, auth, etc.).
    #[error("venue rejected action: {0}")]
    Rejected(#[source] Box<dyn Error + Send + Sync>),

    /// The transport (WS/REST) failed; the supervisor reconnects/resyncs.
    #[error("venue transport error: {0}")]
    Transport(#[source] Box<dyn Error + Send + Sync>),
}
