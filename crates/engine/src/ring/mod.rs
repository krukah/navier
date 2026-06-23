//! The SPSC rings (RUNTIME §1, §4): the `ingress()`/`egress()` constructors and their
//! producer/consumer halves — [`IngressTx`]/[`IngressRx`] (control plane → engine) and
//! [`EgressTx`]/[`EgressRx`] (engine → control plane) — the two async↔sync edges.

mod egress_rx;
mod egress_tx;
mod feedback_rx;
mod feedback_tx;
mod ingress_rx;
mod ingress_tx;
mod spsc;

pub use egress_rx::*;
pub use egress_tx::*;
pub use feedback_rx::*;
pub use feedback_tx::*;
pub use ingress_rx::*;
pub use ingress_tx::*;
pub use spsc::*;
