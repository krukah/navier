//! The crate error type. `app` uses `anyhow`; this crate does not (CONVENTIONS §2), so it surfaces
//! a concrete error the composition root can map.

/// A failure running the cockpit — terminal I/O or a venue op.
#[derive(thiserror::Error, Debug)]
pub enum TuiError {
    /// Terminal setup, draw, or teardown failed.
    #[error("terminal error: {0}")]
    Terminal(#[from] std::io::Error),

    /// A venue read/write failed.
    #[error(transparent)]
    Venue(#[from] venue::VenueError),
}
