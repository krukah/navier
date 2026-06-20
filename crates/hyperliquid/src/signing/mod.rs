//! msgpack action-hashing and EIP-712 signing: the [`action_hash`], the L1 phantom-agent and
//! user-signed digests, the [`Signature`], and the [`AgentWallet`]/[`MasterWallet`] signers.
//! `phantom_agent`/`user_signed` are internal digest helpers.

mod action_hash;
mod agent_wallet;
mod master_wallet;
mod phantom_agent;
mod sign_error;
mod signature;
mod user_signed;

pub use action_hash::*;
pub use agent_wallet::*;
pub use master_wallet::*;
pub(crate) use phantom_agent::*;
pub use sign_error::*;
pub use signature::*;
pub(crate) use user_signed::*;
