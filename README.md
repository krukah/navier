# navier

A market maker for Hyperliquid perpetual futures, in Rust.

It trades on testnet today. The one strategy is an uncalibrated microprice ladder with inventory
skew, so don't expect it to make money. The interesting part is the machinery around it: a
deterministic engine, a Hyperliquid client verified byte for byte against the official SDK, and a
simulator that replays recorded data through the same code that trades.

## Design

The venue is across the public internet, so round-trip time sets the floor. navier doesn't chase
nanoseconds. It aims to never be its own bottleneck: no allocation, locks or syscalls in the
decision loop, and the same inputs always produce the same orders.

Two planes, joined by two lock-free SPSC rings:

- **Control plane** (tokio): sockets, signing, reconnects, rate limits, telemetry. Makes no
  trading decisions.
- **Engine** (one pinned, busy-spinning thread): `book → signal → strategy → allocator → risk → oms`.

```mermaid
flowchart LR
    cp["control plane (tokio)<br/>WS/REST · sign · resync"]
    eng["engine (pinned thread)<br/>book→signal→strategy→<br/>allocator→risk→oms"]
    cp -->|"market events"| eng
    eng -->|"order plans"| cp
```

Strategies are pure functions of a shared feature snapshot and their inventory. An allocator nets
their quotes into one target book per instrument, risk clamps it, and the OMS diffs it against
what's resting into the smallest set of venue actions.

## Crates

| Crate         | Does                                                                     |
| ------------- | ------------------------------------------------------------------------ |
| `base`        | Fixed-point `Price`/`Qty`, ids, clocks. No I/O.                          |
| `book`        | L2 book reconstruction, microprice, imbalance.                           |
| `venue`       | Venue traits and normalized events. Nothing else depends on Hyperliquid. |
| `hyperliquid` | WS/REST, msgpack + EIP-712 signing, nonces, `scheduleCancel`.            |
| `signal`      | Features: microprice, OFI, CVD, VPIN, funding.                           |
| `strategy`    | The `Strategy` trait, the allocator, the market-making ladder.           |
| `risk`        | Pre-trade caps, price bands, kill switch.                                |
| `oms`         | Order lifecycle, target-book diffing, reconciliation.                    |
| `engine`      | The runtime: threads, rings, shutdown.                                   |
| `record`      | On-disk journal of market data and own orders.                           |
| `sim`         | Replays a journal through the live code paths.                           |
| `research`    | Offline calibration over recorded and archived data (polars, duckdb).    |
| `vitals`      | Logs, Prometheus metrics, hot-loop latency histograms.                   |
| `tui`         | Terminal cockpit for manual orders.                                      |
| `app`         | The `navier` binary.                                                     |

## Running

```sh
cargo run -p app --bin navier -- tape                    # watch the live feed
cargo run -p app --bin navier -- record eth.journal      # journal it to disk
cargo run -p app --bin navier -- backtest eth.journal    # replay it through the strategy
cargo run -p app --bin navier -- trade testnet           # quote on testnet
```

Run `navier` with no arguments for the rest: manual orders, flattening, a terminal cockpit.

Trading needs `NAVIER_AGENT_KEY` and `NAVIER_ACCOUNT_ADDRESS`. The agent key can trade but not
withdraw. [docs/OPERATIONS.md](./docs/OPERATIONS.md) covers keys, funding and approval; the
`justfile` wraps each step. Parameters live in `config/trade.toml`.

`just ci` runs format, lint, build, tests and docs. [infra/](./infra/README.md) has the local Prometheus and Grafana stack.

## Docs

- [DECISIONS](./docs/DECISIONS.md): the architecture decisions and why
- [ARCHITECTURE](./docs/ARCHITECTURE.md), [RUNTIME](./docs/RUNTIME.md): crates, threads, clocks
- [venue/HYPERLIQUID](./docs/venue/HYPERLIQUID.md): the wire protocol, signing, rate limits, funding
- [SIGNALS](./docs/SIGNALS.md), [strategy/](./docs/strategy/): features and strategies
- [OMS](./docs/OMS.md), [RISK](./docs/RISK.md): orders and limits
- [RESEARCH](./docs/RESEARCH.md): recording, replay, calibration
- [CONVENTIONS](./docs/CONVENTIONS.md), [GLOSSARY](./docs/GLOSSARY.md)

## License

MIT
