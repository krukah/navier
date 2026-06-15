//! `navier-hyperliquid` — the Hyperliquid venue implementation.
//!
//! Implements the `navier-venue` traits against live HL: WS feeds (`l2Book`/`bbo`/
//! `trades`/`activeAssetCtx`/user channels), REST `info`/`exchange`, WS `post` action
//! send, msgpack action hashing + phantom-agent EIP-712 signing with agent wallets,
//! nonce management, `scheduleCancel`, asset-index/price-rounding, and normalization to
//! `navier-core` types. The one crate where wire correctness lives, encoded once
//! (CONVENTIONS §9, CLAUDE.md §5.4); verified against the live Python SDK before each
//! action is implemented.
//!
//! Phase-1 status: the **read path** — subscription messages, market-data frame parsing,
//! and normalization into venue-agnostic `MarketEvent`s — is here and golden-tested. The
//! live tokio WS reader task (connection, ping/reconnect,
//! pushing onto the ingress ring) lands with the engine/ring integration. The write path
//! (signing, nonces, action send) is Phase 3.
//!
//! Parsing uses `serde_json` for now; the hot-path target is `sonic-rs` with borrowed/
//! zero-copy fields (CONVENTIONS §9, TODO-VERIFY) — the serde structs port directly.
//!
//! The **only** crate `navier-app` may depend on for a concrete venue. See
//! `docs/venue/HYPERLIQUID.md`.

mod normalize;
mod parse;
mod subscribe;

pub use normalize::{NormalizeError, normalize_bbo, normalize_book, normalize_trades};
pub use parse::{Inbound, ParseError, WsBbo, WsBook, WsLevel, WsTrade, parse_message};
pub use subscribe::{subscribe_bbo, subscribe_l2book, subscribe_trades};
