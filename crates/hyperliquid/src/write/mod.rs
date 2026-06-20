//! The Hyperliquid **write path** (HYPERLIQUID §4–§10), grouped as a facade like `ws`/`errors`.
//!
//! The `L1Action` catalog and its wire structs, msgpack action-hashing + phantom-agent EIP-712
//! signing (`AgentWallet`), the per-agent `Nonce`, the `OrderPlan → L1Action` `translate`, the
//! `/exchange` `ExchangeRequest` + WS `PostRequest` envelopes and the sync `Execution` sink, the
//! `scheduleCancel` `DeadMansSwitch`, and the user-signed `approveAgent` scheme (`MasterWallet`).
//! Every signed action is proven byte-for-byte against the Python SDK (`tests/signing_golden.rs`,
//! `tests/golden/`). Encoded once; the engine never builds wire bytes (CLAUDE §5.4).

mod action_hash;
mod action_sender;
mod agent_wallet;
mod approve_agent;
mod approve_agent_request;
mod batch_modify_action;
mod cancel_action;
mod cancel_by_cloid_action;
mod dead_mans_switch;
mod exchange;
mod execution;
mod l1_action;
mod master_wallet;
mod modify_target;
mod network;
mod nonce;
mod order_action;
mod order_wire;
mod phantom_agent;
mod post_request;
mod schedule_cancel_action;
mod sign_error;
mod signature;
mod tif;
mod translate;
mod user_signed;
mod wire_decimal;

pub use action_hash::*;
pub use action_sender::*;
pub use agent_wallet::*;
pub use approve_agent::*;
pub use approve_agent_request::*;
pub use batch_modify_action::*;
pub use cancel_action::*;
pub use cancel_by_cloid_action::*;
pub use dead_mans_switch::*;
pub use exchange::*;
pub use execution::*;
pub use l1_action::*;
pub use master_wallet::*;
pub use modify_target::*;
pub use network::*;
pub use nonce::*;
pub use order_action::*;
pub use order_wire::*;
pub(crate) use phantom_agent::*;
pub use post_request::*;
pub use schedule_cancel_action::*;
pub use sign_error::*;
pub use signature::*;
pub use tif::*;
pub use translate::*;
pub(crate) use user_signed::*;
pub(crate) use wire_decimal::*;
