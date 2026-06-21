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
    ks["master keystore<br/>(~/.foundry/keystores)"]
    dep["deposit: USDC transfer → Bridge2"]
  end
  subgraph navier["navier — Hyperliquid API"]
    appr["agent: approveAgent (master-signed)"]
    fau["faucet: claimDrip (unsigned)"]
    trd["trade: order flow (agent-signed)"]
  end
  ks -->|"decrypt on demand"| appr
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
| **master** | full — can withdraw             | a `cast` keystore (encrypted) | `cast` (deposit), `navier agent` |
| **agent**  | trade only — **cannot withdraw**| `.env` or its own keystore    | `navier trade` (every order)     |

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

### 3.1 Create the master keystore

```bash
cast wallet import navier-master --interactive    # paste a funded key; set a password
cast wallet address --account navier-master       # → your account address
```
`just keystore-new` · `just addr`. The key is encrypted at rest in `~/.foundry/keystores`.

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
cast send --rpc-url https://arb1.arbitrum.io/rpc --account navier-master \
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

Two paths. **Keystore-native** (preferred — the agent key never touches navier):

```bash
cast wallet new ~/.foundry/keystores navier-agent -p          # generate the agent, encrypted
AGENT_ADDR=$(cast wallet address --account navier-agent)
NAVIER_MASTER_KEY=$(cast wallet decrypt-keystore navier-master) \
  navier agent testnet --agent-address $AGENT_ADDR --submit   # master signs approveAgent
```
`just agent-new` then `just agent-approve $AGENT_ADDR`.

**Mint-in-place** (navier generates + prints the key — quicker, less hygienic):

```bash
NAVIER_MASTER_KEY=$(cast wallet decrypt-keystore navier-master) navier agent testnet --submit
```
`just agent-mint`. Either way, drop `--submit` for a dry run that prints the signed request first.

### 3.6 Run the live loop

```bash
export NAVIER_AGENT_KEY=$(cast wallet decrypt-keystore navier-agent)   # or paste the minted key
export NAVIER_ACCOUNT_ADDRESS=$(cast wallet address --account navier-master)
navier trade testnet
```
`just trade`. Tunables live in `config/trade.toml` (`--config <path>`); signals in
`config/calibration.toml`. See the `trade` doc-comment and [`README.md`](../README.md).

---

## 4. Secrets

- Put `NAVIER_AGENT_KEY` / `NAVIER_ACCOUNT_ADDRESS` in `./.env` (git-ignored) — `just` auto-loads it.
- Never put the **master** key in `.env` or a CLI arg. Decrypt it from the keystore for the single
  `navier agent` call, as above. `navier agent` only ever reads `NAVIER_MASTER_KEY` from the env.
- The agent key is low-privilege (no withdraw) but still rotate it if leaked: mint a fresh agent and
  re-`approveAgent`; the old one keeps working until you cancel it, so revoke deliberately.
