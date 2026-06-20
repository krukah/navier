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
//! sink pushes onto the ingress ring in the engine slice.
//!
//! Write-path status (WP-1/WP-2): the **signing core** is here — the [`L1Action`] catalog and
//! its wire structs, [`action_hash`] (msgpack preimage + nonce/vault/expires bytes), the
//! phantom-agent EIP-712 digest, and [`AgentWallet::sign_l1`] producing the `{r,s,v}`
//! [`Signature`]. Proven byte-for-byte against the Python SDK by `tests/signing_golden.rs`. The
//! `OrderPlan` translate layer, the WS `post` sender, and `scheduleCancel` orchestration are
//! later WP steps.
//!
//! Parsing uses `serde_json` for now; the hot-path target is `sonic-rs` with borrowed/
//! zero-copy fields (CONVENTIONS §9, TODO-VERIFY) — the serde structs port directly.
//!
//! The **only** crate `app` may depend on for a concrete venue. See
//! `docs/venue/HYPERLIQUID.md`.

mod action_hash;
mod agent_wallet;
mod approve_agent;
mod archive;
mod batch_modify_action;
mod cancel_action;
mod cancel_by_cloid_action;
mod dead_mans_switch;
mod envelope;
mod exchange;
mod execution;
mod inbound;
mod l1_action;
mod master_wallet;
mod meta;
mod meta_error;
mod modify_target;
mod network;
mod nonce;
mod normalize;
mod order_action;
mod order_wire;
mod parse_error;
mod phantom_agent;
mod post_request;
mod probe;
mod reader;
mod schedule_cancel_action;
mod sign_error;
mod signature;
mod subscribe;
mod subscription;
mod tif;
mod translate;
mod user_signed;
mod wire_decimal;
mod ws_asset_ctx;
mod ws_bbo;
mod ws_book;
mod ws_ctx;
mod ws_error;
mod ws_level;
mod ws_trade;

pub use action_hash::action_hash;
pub use agent_wallet::AgentWallet;
pub use approve_agent::ApproveAgent;
pub use archive::{ArchiveError, archive_book_event};
pub use batch_modify_action::BatchModifyAction;
pub use cancel_action::CancelAction;
pub use cancel_by_cloid_action::CancelByCloidAction;
pub use dead_mans_switch::DeadMansSwitch;
pub use envelope::parse_message;
pub use exchange::ExchangeRequest;
pub use execution::Execution;
pub use inbound::Inbound;
pub use l1_action::L1Action;
pub use master_wallet::MasterWallet;
pub use meta::{fetch_universe, parse_universe};
pub use meta_error::MetaError;
pub use modify_target::ModifyTarget;
pub use network::Network;
pub use nonce::Nonce;
pub use normalize::{
    NormalizeError, normalize_asset_ctx, normalize_bbo, normalize_book, normalize_trades,
};
pub use order_action::OrderAction;
pub use order_wire::OrderWire;
pub use parse_error::ParseError;
pub use post_request::PostRequest;
pub use probe::probe_frames;
pub use reader::{Reader, handle_message};
pub use schedule_cancel_action::ScheduleCancelAction;
pub use sign_error::SignError;
pub use signature::Signature;
pub use subscribe::{subscribe_asset_ctx, subscribe_bbo, subscribe_l2book, subscribe_trades};
pub use tif::Tif;
pub use translate::translate;
pub use ws_asset_ctx::WsAssetCtx;
pub use ws_bbo::WsBbo;
pub use ws_book::WsBook;
pub use ws_ctx::WsCtx;
pub use ws_error::WsError;
pub use ws_level::WsLevel;
pub use ws_trade::WsTrade;
