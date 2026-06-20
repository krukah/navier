//! The `agent` subcommand (operator, run once): mint a fresh agent wallet and authorize it via a
//! user-signed `approveAgent` (HYPERLIQUID §4.2/§4.3). The agent can sign orders but never
//! withdraw. **Dry-runs by default** — it prints the new agent key and the signed request; `--submit`
//! actually sends it to the venue. The funded master key comes from `$NAVIER_MASTER_KEY`, never a CLI
//! argument (so it never lands in shell history or the process list).

use anyhow::{Context, Result, bail};
use base::WallClock;
use hyperliquid::{MasterWallet, Network, generate_agent_key};

use crate::clock::SystemWall;

/// `navier agent [testnet|mainnet] [--name <name>] [--submit]`. Defaults to testnet,
/// no name, dry-run.
pub(crate) async fn run(args: Vec<String>) -> Result<()> {
    let network = match args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(String::as_str)
    {
        Some("mainnet") => Network::Mainnet,
        Some("testnet") | None => Network::Testnet,
        Some(other) => bail!("unknown network {other:?} — expected testnet|mainnet"),
    };
    let name = flag_value(&args, "--name").unwrap_or_default();
    let submit = args.iter().any(|a| a == "--submit");

    let master_key = std::env::var("NAVIER_MASTER_KEY")
        .context("set NAVIER_MASTER_KEY to the funded master private key (0x-hex)")?;
    let master = MasterWallet::from_hex(&master_key, network)?;
    let (agent_key, agent) = generate_agent_key();
    let nonce = SystemWall.now_unix_ms().millis();
    let request = master.approve_agent_request(agent, &name, nonce)?;

    println!("network:        {network:?}");
    println!("master address: {:#x}", master.address());
    println!("agent address:  {agent:#x}");
    println!("AGENT PRIVATE KEY — store it securely (e.g. $NAVIER_AGENT_KEY) and never reuse:");
    println!("  {agent_key}");
    println!("\napproveAgent request:\n{}", request.to_pretty_json());

    if submit {
        println!("\nsubmitting to {}/exchange …", network.rest_url());
        println!("response: {}", request.submit(network).await?);
    } else {
        println!(
            "\n(dry run — re-run with --submit to send to {}/exchange)",
            network.rest_url()
        );
    }
    Ok(())
}

/// The value following `flag` in `args`, if present.
fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .cloned()
}
