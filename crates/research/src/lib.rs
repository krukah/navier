//! `research` — the offline Rust research layer (ADR-0003).
//!
//! Reads recorded data and fits the parameters the strategies consume. The seam is the
//! recorded format + signal definitions, the same as the live/sim path: this crate decodes
//! the tier-1 journal via the canonical `record` decoder (not a second implementation) and
//! the signal-output CSV `navier signals` emits — it never recomputes hot-path accumulators.
//!
//! Modules (one type per file, CONVENTIONS §10): [`Record`]/[`load`] read the journal,
//! [`Sample`] + [`Fit`] back the OFI price-impact regression, and [`calibrate`] folds them
//! into the SIGNALS §10 calibration report. The Parquet *lake* (`lake`) and the Reservoir
//! VPIN refit (`reservoir`) carry the heavier `polars`/`duckdb` deps and land beside these.
//! [`viz`] renders the CVD/OFI/VPIN/microprice figures from the signal CSV (SVG + animated GIF).
//!
//! Nothing here is on the live path: the heavy columnar/DB deps are quarantined in this leaf,
//! which `app` does not depend on, so the live binary never compiles them.

mod calibrate;
mod fit;
mod lake;
pub mod microprice;
mod record;
mod reservoir;
mod sample;
pub mod viz;

pub use calibrate::{OFI_WINDOW_SECS, calibrate, ofi_impact, ofi_impact_value, read_signals};
pub use fit::Fit;
pub use lake::{STREAMS, scan, transcode};
pub use record::{Record, load};
pub use reservoir::{DEFAULT_WEEK, bucket_usd, fit};
pub use sample::Sample;
