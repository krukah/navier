# navier — operator runbook (Foundry-native). Requires `cast` (Foundry) and the `navier` binary;
# `just` itself is optional sugar over the commands. Full story: docs/OPERATIONS.md.
#
# Key model: cast does the Arbitrum on-chain; navier signs the Hyperliquid-API actions
# (approveAgent, faucet, trade). Keys are raw hex in the environment — export them from a password
# manager (or a git-ignored .env, auto-loaded below). Two keys, two privilege levels:
#   NAVIER_MASTER_KEY       funded, can withdraw — needed only for `deposit` and `agent-*`
#   NAVIER_AGENT_KEY        trades, cannot withdraw — the bot runs on it
#   NAVIER_ACCOUNT_ADDRESS  the master address (what the bot watches; where funds live)
# Keep the MASTER key out of .env — export it per-session from your password manager. The agent key
# (no withdraw) in .env is fine. Prefer encrypted keystores instead? swap "$NAVIER_MASTER_KEY" for
# "--account <name>", or set NAVIER_MASTER_KEY from `cast wallet decrypt-keystore <name>`.

set dotenv-load                                           # load ./.env (NAVIER_AGENT_KEY, …) if present

rpc      := env_var_or_default("ARB_RPC_URL", "https://arb1.arbitrum.io/rpc")
usdc     := "0xaf88d065e77c8cC2239327C5EDb3A432268e5831" # native USDC (Circle), Arbitrum One, 6 decimals
bridge   := "0x2df1c51e09aecf9cacb7bc98cb1742757f163df7" # HL Bridge2 — run `just bridge` and verify before depositing

# list the recipes
default:
    @just --list

# generate a fresh keypair (Address + Private key) — copy the private key into your password manager
key-new:
    cast wallet new

# the master account address derived from $NAVIER_MASTER_KEY (this is NAVIER_ACCOUNT_ADDRESS)
addr:
    @cast wallet address --private-key "$NAVIER_MASTER_KEY"

# ETH (gas) + USDC balances of the master account on Arbitrum
balances:
    @echo "address: $(just addr)"
    @echo "ETH:     $(cast balance --ether --rpc-url {{rpc}} $(just addr))"
    @echo "USDC:    $(cast call --rpc-url {{rpc}} {{usdc}} 'balanceOf(address)(uint256)' $(just addr)) (raw, /1e6)"

# the canonical Bridge2 sources — eyeball the address before sending real funds
bridge:
    @echo "HL Bridge2 (Arbitrum One): {{bridge}}"
    @echo "  verify on Arbiscan: https://arbiscan.io/address/{{bridge}}"
    @echo "  HL docs:            https://hyperliquid.gitbook.io/hyperliquid-docs/for-developers/api/bridge2"

# deposit WHOLE USDC into Hyperliquid via Bridge2 (a plain transfer). e.g. `just deposit 10`
deposit whole_usdc:
    @echo "depositing {{whole_usdc}} USDC to Bridge2 {{bridge}} — verify the address with: just bridge"
    cast send --rpc-url {{rpc}} --private-key "$NAVIER_MASTER_KEY" \
        {{usdc}} "transfer(address,uint256)" {{bridge}} $(( {{whole_usdc}} * 1000000 ))

# authorize the agent ($NAVIER_AGENT_KEY) under the master ($NAVIER_MASTER_KEY); the agent key never leaves env
approve network="testnet" name="navier":
    navier agent {{network}} --name {{name}} \
        --agent-address $(cast wallet address --private-key "$NAVIER_AGENT_KEY") --submit

# OR mint+approve in one step (navier generates and prints a fresh agent key)
mint network="testnet" name="navier":
    navier agent {{network}} --name {{name}} --submit

# claim the testnet faucet (1,000 mock USDC) for $NAVIER_ACCOUNT_ADDRESS
faucet network="testnet":
    navier faucet {{network}}

# run the live MM loop (NAVIER_AGENT_KEY + NAVIER_ACCOUNT_ADDRESS from env / ./.env)
trade network="testnet":
    navier trade {{network}}

# agents approved to trade for $NAVIER_ACCOUNT_ADDRESS, with expiry — the companion to
# `just position`. An agent must appear here (future validUntil) before it can sign trades.
agents network="testnet":
    @api=$([ "{{network}}" = "mainnet" ] && echo "https://api.hyperliquid.xyz" || echo "https://api.hyperliquid-testnet.xyz"); \
        echo "{{network}}: agents approved for $NAVIER_ACCOUNT_ADDRESS"; \
        curl -s -X POST $api/info -H 'content-type: application/json' \
        -d '{"type":"extraAgents","user":"'"$NAVIER_ACCOUNT_ADDRESS"'"}' | python3 -c 'import sys,json,datetime as dt; a=json.load(sys.stdin) or []; print("  none — approve one with: just approve {{network}}") if not a else [print("  ",x["address"],"name="+str(x.get("name")),"validUntil="+dt.datetime.fromtimestamp(x["validUntil"]/1000,dt.timezone.utc).strftime("%Y-%m-%d %H:%M UTC")) for x in a]'

# position, uPnL, account value, and open orders for $NAVIER_ACCOUNT_ADDRESS. Defaults to
# testnet; `just position mainnet` hits the live account. live view: watch -n 2 just position
position network="testnet":
    @api=$([ "{{network}}" = "mainnet" ] && echo "https://api.hyperliquid.xyz" || echo "https://api.hyperliquid-testnet.xyz"); \
        echo "{{network}}: $NAVIER_ACCOUNT_ADDRESS"; \
        curl -s -X POST $api/info -H 'content-type: application/json' \
        -d '{"type":"clearinghouseState","user":"'"$NAVIER_ACCOUNT_ADDRESS"'"}' | python3 -c 'import sys,json; d=json.load(sys.stdin); m=d["marginSummary"]; print("account "+m["accountValue"]+" USDC   withdrawable "+d["withdrawable"]); [print("  ",p["position"]["coin"],"sz="+p["position"]["szi"],"entry="+str(p["position"].get("entryPx")),"uPnL="+p["position"]["unrealizedPnl"]) for p in d["assetPositions"]] or print("  flat (no open position)")'; \
        echo "open orders:"; \
        curl -s -X POST $api/info -H 'content-type: application/json' \
        -d '{"type":"openOrders","user":"'"$NAVIER_ACCOUNT_ADDRESS"'"}' | python3 -c 'import sys,json; o=json.load(sys.stdin); print("  "+str(len(o))+" resting"); [print("  ",x["side"],x["coin"],"px="+x["limitPx"],"sz="+x["sz"]) for x in sorted(o,key=lambda r: -float(r["limitPx"]))]'

# the shared house style (github:krukah/lint): treefmt + manifest checks, then House Lint over every file
lint:
    nix flake check -L
    nix run .#lints -- --all

# render the whole-workspace rustdoc (warnings denied, mirrors the `docs` CI job) → target/doc/navier/index.html
doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace

# same, then open the crate index in a browser
doc-open:
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace --open

# compile the TypeScript dashboards (Grafana Foundation SDK) → infra/grafana/dashboards/*.json
dash:
    cd infra/grafana/sdk && npm ci && npm run build

# fail if the committed dashboard JSON is stale vs its Grafonnet source (CI drift gate)
dash-check: dash
    git diff --exit-code infra/grafana/dashboards

# typecheck the (un-deployed) Pulumi AWS scaffold — never deploys (needs node)
iac-check:
    cd infra/aws/pulumi && npm ci && npx tsc --noEmit

# Mirrors ci.yml (warnings denied); excludes `research` — `just ci-research`/`ci-all` cover it.
# the CI `check` job locally — clippy · build · test · doc (formatting lives in `just lint` / `nix fmt`)
ci:
    RUSTFLAGS="-D warnings" cargo clippy --locked --workspace --exclude research --all-targets -- -D warnings
    RUSTFLAGS="-D warnings" cargo build --locked --workspace --exclude research --all-targets
    RUSTFLAGS="-D warnings" cargo test --locked --workspace --exclude research
    RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --exclude research --no-deps

# the CI `research` job (offline calibration crate — polars + duckdb, slow first build)
ci-research:
    RUSTFLAGS="-D warnings" cargo clippy --locked -p research --all-targets -- -D warnings
    cargo test --locked -p research
    RUSTDOCFLAGS="-D warnings" cargo doc --locked -p research --no-deps

# the CI `deny` job (licenses · advisories · bans) — needs `cargo install cargo-deny`
ci-deny:
    cargo deny --config .github/deny.toml check

# everything CI runs (core + research + deny + lint)
ci-all: ci ci-research ci-deny lint
