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
//! Phase-1 status: the **read path** — subscription messages, market-data frame parsing,
//! and normalization into venue-agnostic `MarketEvent`s — is here and golden-tested. The
//! live tokio WS reader task (connection, ping/reconnect,
//! pushing onto the ingress ring) lands with the engine/ring integration. The write path
//! (signing, nonces, action send) is Phase 3.
//!
//! Parsing uses `serde_json` for now; the hot-path target is `sonic-rs` with borrowed/
//! zero-copy fields (CONVENTIONS §9, TODO-VERIFY) — the serde structs port directly.
//!
//! The **only** crate `app` may depend on for a concrete venue. See
//! `docs/venue/HYPERLIQUID.md`.

mod envelope;
mod inbound;
mod normalize;
mod parse_error;
mod subscribe;
mod subscription;
mod ws_bbo;
mod ws_book;
mod ws_level;
mod ws_trade;

pub use envelope::parse_message;
pub use inbound::Inbound;
pub use normalize::{NormalizeError, normalize_bbo, normalize_book, normalize_trades};
pub use parse_error::ParseError;
pub use subscribe::{subscribe_bbo, subscribe_l2book, subscribe_trades};
pub use ws_bbo::WsBbo;
pub use ws_book::WsBook;
pub use ws_level::WsLevel;
pub use ws_trade::WsTrade;
