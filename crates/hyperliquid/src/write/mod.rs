//! The Hyperliquid **write path** (HYPERLIQUID §4–§10), grouped as a facade like `ws`/`errors`.
//!
//! The `L1Action` catalog and its wire structs, msgpack action-hashing + phantom-agent EIP-712
//! signing (`AgentWallet`), the per-agent `Nonce`, the `OrderPlan → L1Action` `translate`, the
//! `/exchange` `ExchangeRequest` + WS `PostRequest` envelopes and the sync `Execution` sink, the
//! `scheduleCancel` `DeadMansSwitch`, and the user-signed `approveAgent` scheme (`MasterWallet`).
//! Every signed action is proven byte-for-byte against the Python SDK (`tests/signing_golden.rs`,
//! `tests/golden/`). Encoded once; the engine never builds wire bytes (CLAUDE §5.4).
//!
//! Sub-grouped: [`action`] (the L1Action catalog), [`signing`] (msgpack hash + EIP-712), [`wire`]
//! (the serialized order/decimal/tif/network types), [`send`] (request envelopes, the Execution
//! sink, nonce, dead-man's switch), and `translate` (OrderPlan → L1Action). Re-exported flat.

mod action;
mod send;
mod signing;
mod translate;
mod wire;

pub use action::*;
pub use send::*;
pub use signing::*;
pub use translate::*;
pub use wire::*;
