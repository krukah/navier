//! `research` — the offline Rust research layer (ADR-0003).
//!
//! Reads recorded data and fits the parameters the strategies consume. The seam is the
//! recorded format + signal definitions, the same as the live/sim path: this crate decodes
//! the tier-1 journal via the canonical `record` decoder (not a second implementation) and
//! the signal-output CSV `navier signals` emits — it never recomputes hot-path accumulators.
//!
//! Grouped (CONVENTIONS §0): the `calibration` module fits the SIGNALS §10 priors — [`calibrate`],
//! the [`Fit`] OLS over [`Sample`] rows, the Reservoir VPIN refit; the `data` module is the
//! recorded-data layer — [`Record`]/[`load`] journal decode (the canonical `record` decoder, not a
//! second implementation) + the Parquet lake [`transcode`]/[`scan`]; [`mod@microprice`] validates the
//! microprice prior; [`viz`] renders the CVD/OFI/VPIN/microprice figures. Re-exported flat.
//!
//! Nothing here is on the live path: the heavy columnar/DB deps are quarantined in this leaf,
//! which `app` does not depend on, so the live binary never compiles them.

mod calibration;
mod data;
pub mod microprice;
pub mod viz;

pub use calibration::*;
pub use data::*;
