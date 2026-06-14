//! Venue-layer error type (SKETCH). Concrete implementations map their own failures
//! (WS/REST/signing for HL; never-fails for sim) into this enum.

/// Errors a venue implementation may surface when accepting an `OrderPlan` or sourcing
/// data. Refined as the read/write paths land (Phases 1, 3).
#[derive(thiserror::Error, Debug)]
pub enum VenueError {
    /// The venue rejected an action (rate limit, validation, auth, etc.).
    #[error("venue rejected action: {0}")]
    Rejected(String),

    /// The transport (WS/REST) failed; the supervisor reconnects/resyncs.
    #[error("venue transport error: {0}")]
    Transport(String),
}
