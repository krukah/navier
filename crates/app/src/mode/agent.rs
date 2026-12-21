//! The `agent` subcommand (operator, run once): authorize an agent wallet via a user-signed
//! `approveAgent`. The agent can sign orders but never withdraw. By default a fresh agent is minted
//! and its key printed; with `--agent-address 0x..` an externally generated address is approved and
//! navier never sees its key. Dry-run unless `--submit`; the master key comes from the environment.

use std::io::Write;

use base::WallClock;
use hyperliquid::{MasterWallet, generate_agent_key};

use crate::app_error::AppError;
use crate::cli_args::CliArgs;
use crate::clock::SystemWall;
use crate::env::Env;

/// `navier agent [testnet|mainnet] [--name <name>] [--agent-address 0x..] [--submit]`.
pub(crate) struct Agent;

impl Agent {
    pub(crate) async fn run(mut args: CliArgs) -> Result<(), AppError> {
        let network = args.network();
        let name = args.flag("--name").unwrap_or_default();
        let master = MasterWallet::from_hex(&Env::MasterKey.read()?, network)?;
        let nonce = SystemWall.now_unix_ms().millis();
        let mut out = std::io::stdout().lock();
        writeln!(out, "network:        {network:?}")?;
        writeln!(out, "master address: {:#x}", master.address())?;
        let request = if let Some(agent) = args.flag("--agent-address") {
            writeln!(out, "agent address:  {agent} (external — key stays in your keystore)")?;
            master.approve_agent_request_hex(agent, name, nonce)?
        } else {
            let (agent_key, agent) = generate_agent_key();
            writeln!(out, "agent address:  {agent:#x}")?;
            writeln!(out, "AGENT PRIVATE KEY — store it securely (e.g. $NAVIER_AGENT_KEY) and never reuse:")?;
            writeln!(out, "  {agent_key}")?;
            master.approve_agent_request(agent, name, nonce)?
        };
        writeln!(out, "\napproveAgent request:\n{}", request.to_pretty_json())?;
        if args.has("--submit") {
            writeln!(out, "\nsubmitting to {}/exchange …", network.rest_url())?;
            writeln!(out, "response: {}", request.submit(network).await?)?;
        } else {
            writeln!(out, "\n(dry run — re-run with --submit to send to {}/exchange)", network.rest_url())?;
        }
        Ok(())
    }
}
