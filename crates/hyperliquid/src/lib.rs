//! `hyperliquid` — the Hyperliquid venue implementation.
//!
//! Implements the `venue` traits against live HL: WS feeds (`l2Book`/`bbo`/
//! `trades`/`activeAssetCtx`/user channels), REST `info`/`exchange`, WS `post` action
//! send, msgpack action hashing + phantom-agent EIP-712 signing with agent wallets,
//! nonce management, `scheduleCancel`, asset-index/price-rounding, and normalization to
//! `base` types. The one crate where wire correctness lives, encoded once
//! (CONVENTIONS §9, CLAUDE.md §5.4); verified against the live Python SDK before each
//! action is implemented.
//!
//! Read path (`ws`/`errors` facades): subscription messages, market-data frame parsing,
//! normalization into venue-agnostic `MarketEvent`s, and the live tokio WS [`Reader`] (connect,
//! subscribe, ~50s ping, reconnect, push to a sink). Golden-tested; connect/reconnect
//! integration-verified.
//!
//! Write path (the `write` facade, signature-critical): the [`L1Action`] catalog with msgpack
//! action-hashing ([`action_hash`]) and phantom-agent EIP-712 signing ([`AgentWallet`]), the
//! per-agent [`Nonce`], [`translate`] (`OrderPlan` to actions), the [`ExchangeRequest`] and
//! [`PostRequest`] envelopes with the sync [`Execution`] sink, the [`DeadMansSwitch`], and the
//! user-signed `approveAgent` scheme ([`MasterWallet`]). Every signed action is proven
//! byte-for-byte against the Python SDK; the async transport send (WS `post`/REST) is the
//! remaining piece — it needs a live endpoint.
//!
//! Parsing uses `serde_json` for now; the hot-path target is `sonic-rs` with borrowed/
//! zero-copy fields (CONVENTIONS §9, TODO-VERIFY) — the serde structs port directly.
//!
//! The **only** crate `app` may depend on for a concrete venue. See
//! `docs/venue/HYPERLIQUID.md`.

mod action;
mod archive;
mod errors;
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

pub use action::*;
pub use archive::{ArchiveError, archive_book_event};
pub use errors::{MetaError, ParseError, WsError};
pub use meta::{fetch_universe, parse_universe};
pub use normalize::{
    NormalizeError, normalize_asset_ctx, normalize_bbo, normalize_book, normalize_order_updates,
    normalize_trades, normalize_user_fills,
};
pub use probe::probe_frames;
pub use reader::{Reader, handle_message};
pub use send::*;
pub use signing::*;
pub use translate::*;
pub use wire::*;
pub use ws::{
    Inbound, WsAssetCtx, WsBasicOrder, WsBbo, WsBook, WsCtx, WsFill, WsLevel, WsOrder, WsTrade,
    WsUserFills, parse_message, subscribe_asset_ctx, subscribe_bbo, subscribe_l2book,
    subscribe_order_updates, subscribe_trades, subscribe_user_fills,
};
