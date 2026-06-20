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
mod errors;
mod meta;
mod normalize;
mod probe;
mod reader;
mod ws;

pub use archive::{ArchiveError, archive_book_event};
pub use errors::{MetaError, ParseError, WsError};
pub use meta::{fetch_universe, parse_universe};
pub use normalize::{
    NormalizeError, normalize_asset_ctx, normalize_bbo, normalize_book, normalize_trades,
};
pub use probe::probe_frames;
pub use reader::{Reader, handle_message};
pub use ws::{
    Inbound, WsAssetCtx, WsBbo, WsBook, WsCtx, WsLevel, WsTrade, parse_message,
    subscribe_asset_ctx, subscribe_bbo, subscribe_l2book, subscribe_trades,
};
