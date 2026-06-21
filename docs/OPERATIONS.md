# OPERATIONS — fund, authorize, run

The terminal-native runbook for getting `navier trade` live, from an empty wallet to a quoting bot.
Foundry (`cast`) owns the Arbitrum on-chain + key custody; `navier` owns the Hyperliquid-API actions.
No browser wallet is required except, optionally, the one click on the testnet faucet UI (and even
that is scripted here via `navier faucet`).

See also: [`venue/HYPERLIQUID.md`](./venue/HYPERLIQUID.md) (wire details), the repo-root `justfile`
(every command below as a recipe), [`README.md`](../README.md) (orientation).

---

## 1. The two-key, two-tool model

```mermaid
flowchart LR
  subgraph cast["cast — Arbitrum on-chain + custody"]
    ks["master key<br/>(password manager / env)"]
    dep["deposit: USDC transfer → Bridge2"]
  end
  subgraph navier["navier — Hyperliquid API"]
    appr["agent: approveAgent (master-signed)"]
    fau["faucet: claimDrip (unsigned)"]
    trd["trade: order flow (agent-signed)"]
  end
  ks -->|"export to env"| appr
  ks --> dep
  dep -->|"unlocks"| fau
  appr -->|"authorizes"| agent["agent key<br/>(trades, cannot withdraw)"]
  agent --> trd

  classDef c fill:#1f2937,stroke:#60a5fa,color:#e5e7eb;
  classDef n fill:#1f2937,stroke:#34d399,color:#e5e7eb;
  class ks,dep c;
  class appr,fau,trd n;
```

| Key        | Privilege                       | Lives in                      | Touched by                       |
| ---------- | ------------------------------- | ----------------------------- | -------------------------------- |
| **master** | full — can withdraw             | raw hex in your password manager (env), or a `cast` keystore | `cast` (deposit), `navier agent` |
| **agent**  | trade only — **cannot withdraw**| env / `.env`, or its own keystore | `navier trade` (every order)     |

The master key signs two things, rarely: the deposit (via `cast`) and the one `approveAgent`. The bot
runs 24/7 on the agent key, whose blast radius is bounded — a leaked agent key cannot drain funds
(HYPERLIQUID §4.3). This split is why MetaMask is irrelevant to the running system.

---

## 2. Prerequisites

- [`foundry`](https://book.getfoundry.sh/) (`curl -L https://foundry.paradigm.xyz | bash && foundryup`) — provides `cast`.
- `just` (optional): `brew install just` / `cargo install just`. Without it, run the commands the recipes wrap.
- The `navier` binary: `cargo build --release` → `target/release/app` (alias it `navier`).
- A funded source: a CEX (Coinbase) or any wallet that can send **native USDC + ETH on Arbitrum One**.

---

## 3. The flow

Each step lists the raw command and the `just` recipe. Defaults assume `keystore := navier-master`.

### 3.1 Create the master key

A keypair is just a random 256-bit number; its address is valid on every EVM chain (the chain is
chosen when you *send*, not baked into the key). Generate one and put the **private key** in your
password manager:

```bash
cast wallet new                                          # prints an Address + Private key; writes nothing to disk
export NAVIER_MASTER_KEY=0x...                           # the private key, from your password manager (this session)
cast wallet address --private-key "$NAVIER_MASTER_KEY"   # → your account address (= NAVIER_ACCOUNT_ADDRESS)
```
`just key-new` · `just addr`. Raw keys live in your password manager and are exported to the env only
when needed; nothing is stored in `~/.foundry`. (Prefer encryption at rest? `cast wallet import
navier-master --interactive` makes a password-guarded keystore; then pass `--account navier-master`
instead of `--private-key`, or set `NAVIER_MASTER_KEY=$(cast wallet decrypt-keystore navier-master)`.)

### 3.2 Fund it on Arbitrum

Send **native USDC** (Circle, `0xaf88…5831`) + ~$2 **ETH** for gas to the address above, on the
**Arbitrum One** network. From Coinbase: convert inside the app, then withdraw each with network =
**Arbitrum** (both free, native USDC). Starting from SOL: convert SOL→USDC and SOL→ETH inside
Coinbase first — it's an internal move, no bridge. Verify arrival:

```bash
cast balance --ether --rpc-url https://arb1.arbitrum.io/rpc $(just addr)
cast call --rpc-url https://arb1.arbitrum.io/rpc \
  0xaf88d065e77c8cC2239327C5EDb3A432268e5831 "balanceOf(address)(uint256)" $(just addr)
```
`just balances`.

> ⚠️ Network selection is the one unforgiving step. Pick **Arbitrum**, native USDC. Wrong network can lose funds.

### 3.3 Deposit into Hyperliquid (mainnet)

A deposit is a plain ERC-20 `transfer` of native USDC to **Bridge2** — no approve, no contract method.
≥ 5 USDC (below is lost), credited in < 1 min. **Verify the bridge address first** (HL has rotated bridges):

```bash
just bridge                                       # prints the address + Arbiscan/docs links to eyeball
cast send --rpc-url https://arb1.arbitrum.io/rpc --private-key "$NAVIER_MASTER_KEY" \
  0xaf88d065e77c8cC2239327C5EDb3A432268e5831 "transfer(address,uint256)" \
  0x2df1c51e09aecf9cacb7bc98cb1742757f163df7 10000000   # 10 USDC = 10 * 10^6
```
`just deposit 10`. This mainnet deposit is what unlocks the testnet faucet for this address.

### 3.4 Claim the testnet faucet

```bash
export NAVIER_ACCOUNT_ADDRESS=$(cast wallet address --account navier-master)
navier faucet testnet                             # → 1,000 mock USDC, repeatable every 4h
```
`just faucet`. Unsigned `claimDrip` info POST; gated by the §3.3 mainnet deposit on the same address.

### 3.5 Authorize the trading agent

Two paths. **Separate agent key** (preferred — a distinct, low-privilege key; navier only ever sees
the master to sign the one approval):

```bash
cast wallet new                                              # generate the agent keypair; save its key in your PM
export NAVIER_AGENT_KEY=0x...                                # the agent private key
navier agent testnet --agent-address $(cast wallet address --private-key "$NAVIER_AGENT_KEY") --submit
```
`just agent-approve` — `NAVIER_MASTER_KEY` (env) signs; the agent address is derived from `NAVIER_AGENT_KEY`.

**Mint-in-place** (navier generates + prints a fresh agent key):

```bash
navier agent testnet --submit            # NAVIER_MASTER_KEY from env
```
`just agent-mint`. Either way, drop `--submit` for a dry run that prints the signed request first.

### 3.6 Run the live loop

```bash
export NAVIER_AGENT_KEY=0x...                                          # the agent key, from your PM (or .env)
export NAVIER_ACCOUNT_ADDRESS=$(cast wallet address --private-key "$NAVIER_MASTER_KEY")
navier trade testnet
```
`just trade`. Tunables live in `config/trade.toml` (`--config <path>`); signals in
`config/calibration.toml`. See the `trade` doc-comment and [`README.md`](../README.md).

---

## 4. Secrets

- Put `NAVIER_AGENT_KEY` / `NAVIER_ACCOUNT_ADDRESS` in `./.env` (git-ignored) — `just` auto-loads it.
  The agent key can't withdraw, so `.env` is acceptable.
- Keep the **master** key out of `.env`, out of CLI args, and out of shell history — `export` it from
  your password manager per session (`export NAVIER_MASTER_KEY=$(<pm-cli> read …)`), so history records
  the command, not the key. It is only needed for `deposit` and `agent`.
- The agent key is low-privilege but still rotate it if leaked: mint a fresh agent and re-`approveAgent`;
  the old one keeps working until you cancel it, so revoke deliberately.

---

## 5. Logs & RUST_LOG

Logs go to **stderr** (stdout stays clean for data); level via `RUST_LOG` (default `info`); pretty on a
TTY, JSON when piped (`NAVIER_LOG_FORMAT=pretty|json` forces it). Two crates emit: the binary is crate
**`navier`** (lifecycle, quoting, fills) and the venue is crate **`hyperliquid`** (connection + the
venue's order responses, including **rejections**). Target them by those names — *not* the package name
`app`. A **bare level** (no `=target`) covers both and never mis-targets.

| Goal | `RUST_LOG` |
| --- | --- |
| Fills + lifecycle + **rejections** + errors (default) | `info` |
| + our quoting (order plans, order updates) | `info,navier=debug` |
| + venue acks (resting oids, `post sent`) | `info,navier=debug,hyperliquid=debug` |
| Market feed too | `trace` (firehose) |
| Quiet — errors + rejections only | `warn` |

Two pitfalls, both of which bite a first run:
- **`navier=trace` hides the venue's rejection** — that log is emitted by the `hyperliquid` crate, so a
  `navier`-only filter drops it. Use a bare level, or add `hyperliquid`.
- **`app=…` matches nothing** — the package is `app` but the bin/crate is `navier`.

By level:
- **warn** — `venue rejected order reason="…"` (the exact venue reason), submit/dead-man errors, the LIVE banner.
- **info** — your **fills**, `ws connected`, post-ack fills.
- **debug** — `navier`: `submitting order plan actions=N`, `own order update`; `hyperliquid`: `post sent`, `order resting oid=…`.
- **trace** — `navier`: every market event (bbo / book / trades / funding).
