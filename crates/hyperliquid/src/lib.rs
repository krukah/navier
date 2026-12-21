//! `hyperliquid` — the Hyperliquid venue implementation, and the one crate where wire correctness
//! lives. Read path: WS frame parsing, normalization into `MarketEvent`s, and the live [`Reader`].
//! Write path: the [`L1Action`] catalog, msgpack action hashing and EIP712 signing with agent
//! wallets, nonces, the [`Execution`] sink and [`ActionSender`]. Every signed action is proven
//! byte-for-byte against the Python SDK. See `docs/venue/HYPERLIQUID.md`.

mod account;
mod action;
mod archive;
mod errors;
mod info;
mod meta;
mod normalize;
mod probe;
mod reader;
mod send;
mod signing;
mod translate;
mod wire;
mod ws;

#[cfg(test)]
mod tests;

pub use account::*;
pub use action::*;
pub use archive::*;
pub use errors::*;
pub use info::*;
pub use reader::*;
pub use send::*;
pub use signing::*;
pub use wire::*;
pub use ws::*;
