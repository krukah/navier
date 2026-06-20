//! The ingress SPSC ring (RUNTIME §4): the `ingress()` constructor and its producer/consumer
//! halves [`IngressTx`]/[`IngressRx`] — the one async→sync edge into the engine.

mod rx;
mod spsc;
mod tx;

pub use rx::*;
pub use spsc::*;
pub use tx::*;
