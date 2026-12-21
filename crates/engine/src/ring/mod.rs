//! The SPSC rings, thin `rtrb` wrappers so the primitive stays swappable: ingress (control plane
//! → engine), egress (engine → control plane), and feedback (control plane → engine), each built
//! by its `Tx::ring`. Snapshots and plans carry `Vec`s, so a ring hop is not yet alloc-free.

mod egress_rx;
mod egress_tx;
mod feedback_rx;
mod feedback_tx;
mod ingress_rx;
mod ingress_tx;

pub use egress_rx::*;
pub use egress_tx::*;
pub use feedback_rx::*;
pub use feedback_tx::*;
pub use ingress_rx::*;
pub use ingress_tx::*;
