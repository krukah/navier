# navier — operator runbook (Foundry-native). Requires `cast` (Foundry) and the `navier` binary;
# `just` itself is optional sugar over the commands. Full story: docs/OPERATIONS.md.
#
# Key model: cast owns the Arbitrum on-chain + custody; navier owns the Hyperliquid-API actions
# (approveAgent, faucet, trade). The master key lives only in a cast keystore — recipes that need it
# decrypt on demand and pass it for a single command, never persisting it.

set dotenv-load                                           # load ./.env (NAVIER_AGENT_KEY, …) if present

rpc      := env_var_or_default("ARB_RPC_URL", "https://arb1.arbitrum.io/rpc")
usdc     := "0xaf88d065e77c8cC2239327C5EDb3A432268e5831" # native USDC (Circle), Arbitrum One, 6 decimals
bridge   := "0x2df1c51e09aecf9cacb7bc98cb1742757f163df7" # HL Bridge2 — run `just bridge` and verify before depositing
keystore := env_var_or_default("NAVIER_KEYSTORE", "navier-master")

# list the recipes
default:
    @just --list

# import a funded private key into an encrypted cast keystore (prompts for key + password)
keystore-new:
    cast wallet import {{keystore}} --interactive

# the master account address held in the keystore (this is NAVIER_ACCOUNT_ADDRESS)
addr:
    @cast wallet address --account {{keystore}}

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
    cast send --rpc-url {{rpc}} --account {{keystore}} \
        {{usdc}} "transfer(address,uint256)" {{bridge}} $(( {{whole_usdc}} * 1000000 ))

# generate a fresh agent keypair into its own encrypted keystore (its key is never printed)
agent-new name="navier-agent":
    cast wallet new ~/.foundry/keystores {{name}} -p

# authorize an EXTERNAL agent address (its key stays in your keystore). e.g. `just agent-approve 0xABC…`
agent-approve agent_address network="testnet" name="navier":
    NAVIER_MASTER_KEY=$(cast wallet decrypt-keystore {{keystore}}) \
        navier agent {{network}} --name {{name}} --agent-address {{agent_address}} --submit

# OR mint+approve in one step (navier generates and prints the agent key)
agent-mint network="testnet" name="navier":
    NAVIER_MASTER_KEY=$(cast wallet decrypt-keystore {{keystore}}) \
        navier agent {{network}} --name {{name}} --submit

# claim the testnet faucet (1,000 mock USDC) for $NAVIER_ACCOUNT_ADDRESS
faucet network="testnet":
    navier faucet {{network}}

# run the live MM loop (NAVIER_AGENT_KEY + NAVIER_ACCOUNT_ADDRESS from ./.env)
trade network="testnet":
    navier trade {{network}}
