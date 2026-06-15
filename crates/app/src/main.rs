//! `app` — composition root and binaries.
//!
//! Injects a concrete `venue` implementation (`hyperliquid` live,
//! `sim` for replay) into `engine`, and owns config loading/validation
//! (universe from HL `meta`, per-instrument params, core pinning/isolation, agent-wallet
//! credentials), the CLI, and process lifecycle for the live / recorder / replay
//! binaries. The **only** crate that depends on `hyperliquid` (ADR-0001).
//!
//! Phase-0 skeleton: the eventual subcommands (`trade`, `record`, `replay`) are not yet
//! wired. See `docs/ROADMAP.md`.

use anyhow::Result;

fn main() -> Result<()> {
    // Phase-0 placeholder. Subsequent phases wire config loading, venue selection, and
    // the engine lifecycle here (CONVENTIONS §8; ROADMAP Phases 1/3).
    println!(
        "navier {} — Phase-0 skeleton; no subcommands wired yet.",
        env!("CARGO_PKG_VERSION")
    );
    Ok(())
}
