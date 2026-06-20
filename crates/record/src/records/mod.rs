//! The per-event record DTOs: one self-describing payload type per market/own-order event.

mod asset_ctx_record;
mod bbo_record;
mod l2_snapshot_record;
mod own_fill_record;
mod own_order_record;
mod trade_record;

pub use asset_ctx_record::*;
pub use bbo_record::*;
pub use l2_snapshot_record::*;
pub use own_fill_record::*;
pub use own_order_record::*;
pub use trade_record::*;
