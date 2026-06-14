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
//! Phase-0 skeleton (ROADMAP: read path Phase 1, write path Phase 3). The **only** crate
//! `navier-app` may depend on for a concrete venue. See `docs/venue/HYPERLIQUID.md`.
