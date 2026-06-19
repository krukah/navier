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
//! Phase-1 status: the **read path** is here — subscription messages, market-data frame
//! parsing, normalization into venue-agnostic `MarketEvent`s, and the live tokio WS
//! [`Reader`] (connect, subscribe, ~50s ping, reconnect, push to a sink). The handler and
//! read loop are golden-tested; the connect/reconnect shell is integration-verified. The
//! sink pushes onto the ingress ring in the engine slice. Write path (signing, nonces,
//! action send) is Phase 3.
//!
//! Parsing uses `serde_json` for now; the hot-path target is `sonic-rs` with borrowed/
//! zero-copy fields (CONVENTIONS §9, TODO-VERIFY) — the serde structs port directly.
//!
//! The **only** crate `app` may depend on for a concrete venue. See
//! `docs/venue/HYPERLIQUID.md`.

mod archive;
mod envelope;
mod inbound;
mod meta;
mod meta_error;
mod normalize;
mod parse_error;
mod probe;
mod reader;
mod subscribe;
mod subscription;
mod ws_asset_ctx;
mod ws_bbo;
mod ws_book;
mod ws_ctx;
mod ws_error;
mod ws_level;
mod ws_trade;

pub use archive::{ArchiveError, archive_book_event};
pub use envelope::parse_message;
pub use inbound::Inbound;
pub use meta::{fetch_universe, parse_universe};
pub use meta_error::MetaError;
pub use normalize::{
    NormalizeError, normalize_asset_ctx, normalize_bbo, normalize_book, normalize_trades,
};
pub use parse_error::ParseError;
pub use probe::probe_frames;
pub use reader::{Reader, handle_message};
pub use subscribe::{subscribe_asset_ctx, subscribe_bbo, subscribe_l2book, subscribe_trades};
pub use ws_asset_ctx::WsAssetCtx;
pub use ws_bbo::WsBbo;
pub use ws_book::WsBook;
pub use ws_ctx::WsCtx;
pub use ws_error::WsError;
pub use ws_level::WsLevel;
pub use ws_trade::WsTrade;
