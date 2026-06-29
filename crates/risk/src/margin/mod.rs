//! The account-global margin guard (RISK §3.3): the once-per-tick [`AccountMargin`] summary, the
//! [`MarginPolicy`] escalation seam (default [`MarginBands`]), and the [`MarginGuard`] that maps
//! cross-margin health to a [`Posture`](crate::Posture). Distinct from the per-instrument
//! [`RiskGate`](crate::RiskGate) — cross liquidation is account-global, not per-instrument.

mod account;
mod guard;
mod policy;

pub use account::*;
pub use guard::*;
pub use policy::*;
