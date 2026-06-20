//! The SPSC rings (RUNTIME §1, §4): the `ingress()`/`egress()` constructors and their
//! producer/consumer halves — [`IngressTx`]/[`IngressRx`] (control plane → engine) and
//! [`EgressTx`]/[`EgressRx`] (engine → control plane) — the two async↔sync edges.

mod egress_rx;
mod egress_tx;
mod rx;
mod spsc;
mod tx;

pub use egress_rx::*;
pub use egress_tx::*;
pub use rx::*;
pub use spsc::*;
pub use tx::*;
