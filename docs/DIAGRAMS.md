# Diagrams — the system at a glance

The visual map of `navier`: how the crates layer, how one tick flows, where the trait seams
are, and how the signal substrate composes. Prose specs live in the docs indexed by
[`CLAUDE.md`](../CLAUDE.md) §4.2; this file is the picture. Keep it in sync when structure
changes.

---

## 0. Visual language

Every diagram below speaks the same three-channel language. Each channel carries **one** meaning,
so the diagrams read richly alone and cohere when read together — a crate keeps its colour from
the DAG through the spin loop, the substrate, and the parity gate.

| channel         | encodes             | values                                                                                                                                 |
| --------------- | ------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| **fill colour** | owning crate family | `base`/`vitals` · `book`/`signal` · `venue`/`hyperliquid` · `strategy`/`risk` · `oms`/`record` · `engine` · `sim` · `app` · `research` |
| **shape**       | node role           | hexagon = trait/seam · rounded = impl · stadium = data/buffer · rectangle = module/stage · parallelogram = boundary/ring               |
| **border**      | lifecycle           | thick = hot path (engine thread) · dashed = future/placeholder · plain = live & built                                                  |
| **dashed edge** | _not_ data flow     | a parity / equivalence assertion                                                                                                       |

So: all traits share the hexagon shape; all spin-loop stages share the thick hot-path border;
colour tells you which crate owns the thing in every diagram. Each panel below is a controlled
demo — it varies **only its own channel** and holds the other two constant: the shape row is one
colour with plain borders, the border row one colour and one shape; only the fill row varies colour.

```mermaid
%%{init: {'flowchart': {'rankSpacing': 34, 'nodeSpacing': 18}}}%%
flowchart TB
    subgraph roles["shape = role"]
        direction LR
        r1{{"trait / seam"}}:::kEx ~~~ r2("impl"):::kEx ~~~ r3(["data / buffer"]):::kEx ~~~ r4["module / stage"]:::kEx ~~~ r5[/"boundary / ring"/]:::kEx
    end
    subgraph borderG["border = lifecycle"]
        direction LR
        b1["hot path"]:::kEx ~~~ b2["future / placeholder"]:::kEx ~~~ b3["live &amp; built"]:::kEx
    end
    subgraph fams["fill = crate family"]
        direction LR
        f1["base · vitals"]:::kBase ~~~ f2["book · signal"]:::kSub ~~~ f3["venue · hyperliquid"]:::kVenue ~~~ f4["strategy · risk"]:::kDecide ~~~ f5["oms · record"]:::kExec
        f6["engine"]:::kEngine ~~~ f7["sim"]:::kSim ~~~ f8["app"]:::kApp ~~~ f9["research"]:::kResearch
    end
    roles ~~~ borderG
    borderG ~~~ fams

    class b1 kHot
    class b2 kGhost

    classDef kEx fill:#eceff1,stroke:#78909c,color:#102a43;
    classDef kBase fill:#e3e6ea,stroke:#5f6368,color:#102a43;
    classDef kSub fill:#b2dfdb,stroke:#00897b,color:#102a43;
    classDef kVenue fill:#d1c4e9,stroke:#5e35b1,color:#102a43;
    classDef kDecide fill:#c8e6c9,stroke:#2e7d32,color:#102a43;
    classDef kExec fill:#ffe0b2,stroke:#ef6c00,color:#102a43;
    classDef kEngine fill:#bbdefb,stroke:#1565c0,color:#102a43;
    classDef kSim fill:#f8bbd0,stroke:#c2185b,color:#102a43;
    classDef kApp fill:#fff3b0,stroke:#f9a825,color:#102a43;
    classDef kResearch fill:#d7ccc8,stroke:#6d4c41,color:#3e2723;
    classDef kHot stroke-width:3px;
    classDef kGhost stroke-dasharray:4 3;
```

The `classDef` block is repeated verbatim at the foot of every diagram — mermaid scopes classes
per diagram, so changing the palette means editing each block identically.

---

## 1. Crate dependency DAG

Acyclic, rooted at `base`; the engine/sim program against `venue` traits, never against
`hyperliquid`. Edges point **dependent → dependency**. Every crate also depends on `base`
(the root); those edges are omitted for clarity, as are `app`'s edges to the mid-layer crates
(`app` depends on **all** of them — it is the only crate that may name `hyperliquid`).
`research` is an **offline leaf** (`base` + `record`): nothing depends on it — note no arrow
points _to_ it — so its heavy `polars`/`duckdb` deps never reach the live binary (ADR-0003).
`vitals` is a **foundational infra crate** (`base` only, like `base` itself); the control-plane
crates that emit telemetry depend on it (`engine`, `hyperliquid`, … — CONVENTIONS §5, [OBSERVABILITY](./OBSERVABILITY.md)).

Colour = crate family; the same families recur in every diagram below.

```mermaid
graph TD
    app["app"]:::kApp
    engine:::kEngine
    sim:::kSim
    hyperliquid:::kVenue
    venue:::kVenue
    book:::kSub
    signal:::kSub
    strategy:::kDecide
    risk:::kDecide
    oms:::kExec
    record:::kExec
    research["research"]:::kResearch
    base["base"]:::kBase
    vitals["vitals"]:::kBase

    app --> engine & sim & hyperliquid & vitals
    engine --> venue & book & signal & strategy & risk & oms & vitals
    sim --> venue & book & signal & strategy & risk & oms & record
    hyperliquid --> venue & book & vitals
    strategy --> signal
    risk --> signal
    signal --> book
    oms --> venue
    record --> venue
    research --> record & base
    book --> base
    venue --> base
    vitals --> base

    classDef kBase fill:#e3e6ea,stroke:#5f6368,color:#102a43;
    classDef kSub fill:#b2dfdb,stroke:#00897b,color:#102a43;
    classDef kVenue fill:#d1c4e9,stroke:#5e35b1,color:#102a43;
    classDef kDecide fill:#c8e6c9,stroke:#2e7d32,color:#102a43;
    classDef kExec fill:#ffe0b2,stroke:#ef6c00,color:#102a43;
    classDef kEngine fill:#bbdefb,stroke:#1565c0,color:#102a43;
    classDef kSim fill:#f8bbd0,stroke:#c2185b,color:#102a43;
    classDef kApp fill:#fff3b0,stroke:#f9a825,color:#102a43;
    classDef kResearch fill:#d7ccc8,stroke:#6d4c41,color:#3e2723;
```

---

## 2. The engine spin loop (hot path)

One tick, on the core-pinned engine thread, allocation-free in steady state (RUNTIME §3). It's a
**DAG, not a strict line**: `drain` (1) splits the batch by event type — market data down the
`book → signal` chain (2→3), our own fills into `inventory` (4) — and both branches **rejoin at the
strategies** (5), which read the `Snapshot` and the inventory view together. From there it's
linear: `allocate → risk-gate → diff → egress`. (In the code these are one per-event routing pass, not
separate steps; the numbering is RUNTIME §3's logical order.) Each box reads **`verb → Output (crate)`**
— a lowercase action, the `CamelCase` type it produces (or a plain concept), and the owning crate
(also its fill colour). The **thick border** marks the hot path; the ingress/egress **rings**
(parallelograms) are the async↔sync boundary; the control plane (`sign + send`) closes the loop past
egress — off the hot path; **§8 draws it**. `engine::Pipeline` orchestrates. A per-iteration
telemetry sample (`IterSample` → the `vitals` drain, RUNTIME §10) is pushed wait-free at the loop
boundary — on the hot path but off the data flow, so it too stays in prose, never a `tracing`/`metrics`
macro in-loop (CONVENTIONS §3, §5).

```mermaid
flowchart TB
    ing[/"ingress ring"/]:::kEngine
    s1["1 · drain →<br/>MarketEvents (engine)"]:::kEngine
    s2["2 · apply →<br/>Book (book)"]:::kSub
    s3["3 · compute →<br/>Snapshot (signal)"]:::kSub
    s4["4 · fold fills →<br/>inventory (engine)"]:::kEngine
    s5["5 · run →<br/>IntentBuf (strategy)"]:::kDecide
    s6["6 · allocate →<br/>TargetBook (strategy)"]:::kDecide
    s7["7 · risk-gate →<br/>approved book (risk)"]:::kDecide
    s8["8 · diff →<br/>OrderPlan (oms)"]:::kExec
    egr[/"egress ring"/]:::kEngine

    ing --> s1
    s1 -->|market data| s2
    s2 --> s3
    s1 -->|own fills| s4
    s3 --> s5
    s4 --> s5
    s5 --> s6 --> s7 --> s8 --> egr

    class s1,s2,s3,s4,s5,s6,s7,s8 kHot

    classDef kBase fill:#e3e6ea,stroke:#5f6368,color:#102a43;
    classDef kSub fill:#b2dfdb,stroke:#00897b,color:#102a43;
    classDef kVenue fill:#d1c4e9,stroke:#5e35b1,color:#102a43;
    classDef kDecide fill:#c8e6c9,stroke:#2e7d32,color:#102a43;
    classDef kExec fill:#ffe0b2,stroke:#ef6c00,color:#102a43;
    classDef kEngine fill:#bbdefb,stroke:#1565c0,color:#102a43;
    classDef kSim fill:#f8bbd0,stroke:#c2185b,color:#102a43;
    classDef kApp fill:#fff3b0,stroke:#f9a825,color:#102a43;
    classDef kResearch fill:#d7ccc8,stroke:#6d4c41,color:#3e2723;
    classDef kHot stroke-width:3px;
    classDef kGhost stroke-dasharray:4 3;
```

---

## 3. Trait seams → impls

Every pluggable policy/decision/dependency is a trait with a default impl (CONVENTIONS §11);
plain data stays concrete. **Traits are hexagons; impls are rounded** — the same shapes as the
substrate seams in §4. Each crate is a **band**: trait → its impls, left to right. Colour shows the
owning crate (trait) or the _providing_ crate (impl) — e.g. `base`'s `Clock` is grey but its
`VirtualClock` impl is `sim`-rose. Dashed = not yet built. Top row: infrastructure & `sim` seams.
Bottom row: the hot-path seams in spin-loop order (`signal` → `strategy` → `risk`), mirroring §2.

```mermaid
flowchart TB
    subgraph rowA[" "]
        direction LR
        subgraph gBase["base"]
            direction LR
            Clock{{"Clock / WallClock"}}:::kBase --> TSC("TSC · prod"):::kBase & ManualClock("ManualClock · tests"):::kBase & VirtualClock("VirtualClock · sim"):::kSim
        end
        subgraph gVenue["venue"]
            direction LR
            Venue{{"MarketDataSource /<br/>ExecutionSink /<br/>AccountState"}}:::kVenue --> HL("hyperliquid · live"):::kVenue & JournalSource("JournalSource · sim"):::kSim
        end
        subgraph gSim["sim"]
            direction LR
            FillModel{{"FillModel"}}:::kSim --> MakerFill("MakerFill · conservative"):::kSim & ImmediateFill("ImmediateFill · optimistic"):::kSim
            FeeModel{{"FeeModel"}}:::kSim --> Fees("Fees"):::kSim
            LatencyModel{{"LatencyModel"}}:::kSim --> Latency("Latency"):::kSim
        end
        gBase ~~~ gVenue
        gVenue ~~~ gSim
    end
    subgraph rowB[" "]
        direction LR
        subgraph gSignal["signal"]
            direction LR
            CDF{{"CDF"}}:::kSub --> Normal("Normal"):::kSub & StudentT("Student-t"):::kSub
            LevelWeights{{"LevelWeights"}}:::kSub --> ExpDecay("ExpDecay"):::kSub
            VolEstimator{{"VolEstimator"}}:::kSub --> EwmaVol("EwmaVol"):::kSub
        end
        subgraph gStrat["strategy"]
            direction LR
            Strategy{{"Strategy"}}:::kDecide --> Micropricer("Micropricer · placeholder"):::kDecide & MM("MM"):::kDecide & CARRY("CARRY"):::kDecide & PREDICTION("PREDICTION"):::kDecide
            Allocator{{"Allocator"}}:::kDecide --> Portfolio("Portfolio"):::kDecide
            ConflictPolicy{{"ConflictPolicy"}}:::kDecide --> SumMerge("SumMerge"):::kDecide
        end
        subgraph gRisk["risk"]
            direction LR
            RiskCheck{{"RiskCheck"}}:::kDecide --> PxxBand("PriceBand"):::kDecide & FatFinger("FatFinger"):::kDecide & ReduceOnly("ReduceOnly"):::kDecide & InventoryCap("InventoryCap"):::kDecide & MinNotional("MinNotional"):::kDecide
        end
        gSignal ~~~ gStrat
        gStrat ~~~ gRisk
    end
    rowA ~~~ rowB

    class MM,CARRY,PREDICTION,StudentT kGhost;
    style rowA fill:none,stroke:none;
    style rowB fill:none,stroke:none;

    classDef kBase fill:#e3e6ea,stroke:#5f6368,color:#102a43;
    classDef kSub fill:#b2dfdb,stroke:#00897b,color:#102a43;
    classDef kVenue fill:#d1c4e9,stroke:#5e35b1,color:#102a43;
    classDef kDecide fill:#c8e6c9,stroke:#2e7d32,color:#102a43;
    classDef kExec fill:#ffe0b2,stroke:#ef6c00,color:#102a43;
    classDef kEngine fill:#bbdefb,stroke:#1565c0,color:#102a43;
    classDef kSim fill:#f8bbd0,stroke:#c2185b,color:#102a43;
    classDef kApp fill:#fff3b0,stroke:#f9a825,color:#102a43;
    classDef kResearch fill:#d7ccc8,stroke:#6d4c41,color:#3e2723;
    classDef kHot stroke-width:3px;
    classDef kGhost stroke-dasharray:4 3;
```

---

## 4. The signal substrate

`signal::Substrate` owns per-instrument book reconstruction + the accumulators, and
materializes the two per-tick buffers a `Snapshot` borrows. The closed-form `Fair`
(microprice/mid/spread/imbalance) and the derived `Features` (the stateful signals).

Everything inside is `signal`-teal — one crate. Shape carries the internal structure: the three
internal policy **seams are hexagons** (same as the traits in §3), accumulators are rectangles,
the materialized buffers and the snapshot are data stadiums. Only `consumers` is another colour —
the hand-off out of `signal` into `strategy`/`risk`.

```mermaid
flowchart TD
    cfg(["SubstrateConfig · per-asset<br/>(VPIN bucket by AssetId)"]):::kSub
    subgraph Substrate["signal::Substrate"]
        subgraph AssetSignals["per AssetId — AssetSignals"]
            Book["Book"]:::kSub
            CVD["CVD"]:::kSub
            MultiOfi{{"MultiOfi ·<br/>LevelWeights seam"}}:::kSub
            Vpin{{"Vpin ·<br/>CDF seam"}}:::kSub
            Sigma{{"Sigma ·<br/>VolEstimator seam"}}:::kSub
            Funding["Funding"]:::kSub
        end
    end
    fairbuf(["Fair buffer<br/>(closed-form)"]):::kSub
    featbuf(["Features buffer<br/>(derived)"]):::kSub
    snap(["Snapshot<br/>(read-only, by AssetId)"]):::kSub
    consumers["strategies + risk<br/>read by AssetId"]:::kDecide

    cfg --> Substrate
    Substrate -->|materialize at t| fairbuf
    Substrate -->|materialize at t| featbuf
    fairbuf --> snap
    featbuf --> snap
    snap --> consumers

    style Substrate fill:#e0f2f1,stroke:#00897b,color:#00574b;
    style AssetSignals fill:#d4ece9,stroke:#00897b,color:#00574b;

    classDef kBase fill:#e3e6ea,stroke:#5f6368,color:#102a43;
    classDef kSub fill:#b2dfdb,stroke:#00897b,color:#102a43;
    classDef kVenue fill:#d1c4e9,stroke:#5e35b1,color:#102a43;
    classDef kDecide fill:#c8e6c9,stroke:#2e7d32,color:#102a43;
    classDef kExec fill:#ffe0b2,stroke:#ef6c00,color:#102a43;
    classDef kEngine fill:#bbdefb,stroke:#1565c0,color:#102a43;
    classDef kSim fill:#f8bbd0,stroke:#c2185b,color:#102a43;
    classDef kApp fill:#fff3b0,stroke:#f9a825,color:#102a43;
    classDef kResearch fill:#d7ccc8,stroke:#6d4c41,color:#3e2723;
    classDef kHot stroke-width:3px;
    classDef kGhost stroke-dasharray:4 3;
```

---

## 5. Live == sim == research parity

The engine and the replay harness fold events through the **same** `Substrate` — so signals
are identical live and in backtest by construction, not by coincidence (ADR-0003). This is the
whole point of the replay-parity gate.

Colour separates the branches: `engine`-blue live vs `sim`-rose replay. The shared `Substrate`
carries the **thick hot-path border** — it is the live-path folding code, reused unchanged in
replay. The **dashed edge** is the parity assertion, not data flow.

The third branch closes the loop: the `research` crate (taupe) **reads** the recorded signal
output (the `FeatureRow` trajectory `navier signals` serialises) and calibrates over it — it
never recomputes the accumulators. With one Rust definition and no second implementation, research
parity is structural: there is nothing to drift, hence no assertion to make (unlike the live↔sim
ε_sig edge).

```mermaid
flowchart TD
    live["live HL WS →<br/>hyperliquid::Reader"]:::kVenue
    rec["recorded journal →<br/>sim::JournalSource<br/>+ VirtualClock"]:::kSim
    eng["engine::Pipeline"]:::kEngine
    rep["sim::Replay"]:::kSim
    Substrate["signal::Substrate<br/>one folding implementation"]:::kSub
    eng2(["live → OrderPlan"]):::kExec
    rep2(["replay →<br/>FeatureRow trajectory"]):::kSim
    research["research crate<br/>calibrate · microprice<br/>(reads, never recomputes)"]:::kResearch

    live --> eng
    rec --> rep
    eng --> Substrate
    rep --> Substrate
    Substrate --> eng2
    Substrate --> rep2
    eng2 -. ε-equal .-> rep2
    rep2 -->|"recorded signal output<br/>(CSV · lake/signals)"| research

    class eng,Substrate kHot;

    classDef kBase fill:#e3e6ea,stroke:#5f6368,color:#102a43;
    classDef kSub fill:#b2dfdb,stroke:#00897b,color:#102a43;
    classDef kVenue fill:#d1c4e9,stroke:#5e35b1,color:#102a43;
    classDef kDecide fill:#c8e6c9,stroke:#2e7d32,color:#102a43;
    classDef kExec fill:#ffe0b2,stroke:#ef6c00,color:#102a43;
    classDef kEngine fill:#bbdefb,stroke:#1565c0,color:#102a43;
    classDef kSim fill:#f8bbd0,stroke:#c2185b,color:#102a43;
    classDef kApp fill:#fff3b0,stroke:#f9a825,color:#102a43;
    classDef kResearch fill:#d7ccc8,stroke:#6d4c41,color:#3e2723;
    classDef kHot stroke-width:3px;
    classDef kGhost stroke-dasharray:4 3;
```

---

## 6. The backtest loop (closed loop, P&L)

Where §5 shows _signals_ are identical live vs replay, this shows the full **money path** in `sim`:
the same `engine::Pipeline` drives orders into an in-memory venue, fills come back, and a ledger
marks P&L (RESEARCH §3). `app`'s `backtest` subcommand clocks it — the only crate that sees both
`engine::Pipeline` and `sim`. `Pipeline` carries the **thick hot-path border** (it is the live
folding code, reused unchanged). The seams from §3 (`FillModel`/`FeeModel`/`LatencyModel`) plug into
the venue and ledger.

The one edge that matters most is the **loop-back** `OwnFill → Pipeline`: fills are fed on the
_next_ tick, and a placement goes live at `acts_at(t)` so the **strict `live_at < t` gate** means an
order can never fill the trade it reacted to (the no-self-trade invariant). v1 runs over a recorded
**WS journal** (it has the trade tape `MakerFill` needs); the `l2Book` archive has no trades, so
week-long runs await an archive+fills merge.

```mermaid
flowchart TD
    journal(["recorded WS journal<br/>L2 · BBO · trades · funding"]):::kExec
    src("sim::JournalSource<br/>MarketDataSource + VirtualClock"):::kSim
    pipe["engine::Pipeline<br/>book→signal→strategy→risk→oms"]:::kEngine
    plan(["OrderPlan<br/>place / cancel / batchModify"]):::kExec
    venue("sim::SimVenue<br/>match vs trade tape<br/>FillModel · LatencyModel seams"):::kSim
    fill(["MarketEvent::OwnFill"]):::kVenue
    ledger("sim::Ledger<br/>position · realized/unrealized<br/>fees · funding"):::kSim
    report(["Report<br/>PnL · fills · drawdown · Sharpe"]):::kSim

    journal --> src
    src -->|"events @ t"| pipe
    pipe -->|"OrderPlan"| plan
    plan -->|"apply @ acts_at(t)"| venue
    venue -->|"OwnFill"| fill
    fill -->|"fed next tick"| pipe
    fill -->|"fill + maker fee"| ledger
    src -->|"funding"| ledger
    ledger --> report

    class pipe kHot;

    classDef kBase fill:#e3e6ea,stroke:#5f6368,color:#102a43;
    classDef kSub fill:#b2dfdb,stroke:#00897b,color:#102a43;
    classDef kVenue fill:#d1c4e9,stroke:#5e35b1,color:#102a43;
    classDef kDecide fill:#c8e6c9,stroke:#2e7d32,color:#102a43;
    classDef kExec fill:#ffe0b2,stroke:#ef6c00,color:#102a43;
    classDef kEngine fill:#bbdefb,stroke:#1565c0,color:#102a43;
    classDef kSim fill:#f8bbd0,stroke:#c2185b,color:#102a43;
    classDef kApp fill:#fff3b0,stroke:#f9a825,color:#102a43;
    classDef kResearch fill:#d7ccc8,stroke:#6d4c41,color:#3e2723;
    classDef kHot stroke-width:3px;
    classDef kGhost stroke-dasharray:4 3;
```

---

## 7. The research / calibration pipeline

The offline `research` crate (binary `research`, taupe) turns recorded data into the
calibrated parameters the live `Substrate` consumes. It reads two contracts — the **tier-1 journal**
(via `record`) and the **signal-output CSV** `app` emits from the _same_ `Substrate` (§5), never a
second signal definition. `polars` (Parquet lake) and `duckdb` (requester-pays S3) stay in this leaf,
off the live path.

Sources (orange) feed subcommands (taupe); the calibration subcommands emit a JSON report whose
fitted values are **hand-transcribed** (dashed) into `config/calibration.toml`, which `navier config`
validates back into a live `SubstrateConfig` — closing the loop from recorded data to live parameters.
`transcode`/`scan` (Parquet lake) and `viz` (figures) are auxiliary outputs, not part of that loop.

```mermaid
flowchart TD
    jrnl(["tier-1 journal<br/>navier record"]):::kExec
    arch(["HL l2Book archive (.lz4)"]):::kExec
    s3(["Reservoir fills<br/>S3 requester-pays"]):::kExec
    sig(["signal-output CSV<br/>navier signals · archive"]):::kApp

    cal("calibrate<br/>VPIN bucket · σ/spread · OFI β"):::kResearch
    mic("microprice<br/>g(I,S) forward-drift"):::kResearch
    vp("vpin<br/>ELO bucket from fills · duckdb"):::kResearch
    tx("transcode → scan<br/>Parquet lake · polars"):::kResearch
    vz("viz<br/>CVD/OFI/VPIN/microprice"):::kResearch

    rep(["JSON report · fits"]):::kResearch
    lake(["Parquet lake<br/>multi-day scans"]):::kResearch
    figs(["SVG · GIF figures"]):::kResearch
    toml(["config/calibration.toml<br/>hand-authored"]):::kApp
    cfg(["navier config →<br/>SubstrateConfig (live)"]):::kApp

    jrnl --> sig
    arch --> sig
    jrnl -->|"VPIN / σ / spread tier"| cal
    sig -->|"OFI β tier"| cal
    sig --> mic
    sig --> vz
    s3 --> vp
    jrnl --> tx
    cal --> rep
    mic --> rep
    vp --> rep
    tx --> lake
    vz --> figs
    rep -.->|"transcribe fitted values"| toml
    toml --> cfg

    classDef kBase fill:#e3e6ea,stroke:#5f6368,color:#102a43;
    classDef kSub fill:#b2dfdb,stroke:#00897b,color:#102a43;
    classDef kVenue fill:#d1c4e9,stroke:#5e35b1,color:#102a43;
    classDef kDecide fill:#c8e6c9,stroke:#2e7d32,color:#102a43;
    classDef kExec fill:#ffe0b2,stroke:#ef6c00,color:#102a43;
    classDef kEngine fill:#bbdefb,stroke:#1565c0,color:#102a43;
    classDef kSim fill:#f8bbd0,stroke:#c2185b,color:#102a43;
    classDef kApp fill:#fff3b0,stroke:#f9a825,color:#102a43;
    classDef kResearch fill:#d7ccc8,stroke:#6d4c41,color:#3e2723;
    classDef kHot stroke-width:3px;
    classDef kGhost stroke-dasharray:4 3;
```

---

## 8. The write path (control plane)

What §2 leaves off past the egress ring: how an `OrderPlan` becomes a signed, accepted exchange
action. All of it is **`hyperliquid`-purple, off the hot path** — no thick borders here — and it is
encoded once, against the wire (CLAUDE §5.4). The engine pushes a plan onto the **egress ring**
(`engine`-blue boundary, the handoff from the hot path); from there `translate` maps it to the
`L1Action` catalog, `AgentWallet::sign_l1` produces the action hash (msgpack ++ nonce ++ vault ++
expires → keccak) → phantom-agent EIP-712 digest → secp256k1 `{r,s,v}`, reading a strictly-increasing
`Nonce` off the `WallClock` at the edge, and bundles an `ExchangeRequest`.

The **bounded channel is the single async↔sync seam** (a boundary parallelogram, like the rings in
§2): `submit` stays synchronous — translate + sign are CPU-only — and `try_send`s the ready request,
so the decision path never blocks on I/O and a full channel is backpressure. The **send half is the
`ActionSender`** — async WS `post` (id-correlated, ≤100 inflight) draining the channel, REST
`/exchange` fallback, reconnect-with-backoff; built and unit-tested on its framing/correlation,
**live-verified at WP-8** (the one piece still needing a real endpoint). The `DeadMansSwitch` feeds the same
signing path a `scheduleCancel` on a refresh timer (the venue cancels everything if we die);
`MasterWallet`'s user-signed `approveAgent` mints the agent once, operator-run, off to the side.

The **dashed edge is a parity assertion, not data flow** (same as §5's `ε_sig`): every signed action
is proven **byte-for-byte against the Python SDK's golden vectors** — the wire analogue of the
replay-parity gate. A single wrong msgpack byte flips the hash, and the venue rejects it silently.

```mermaid
flowchart TB
    egr[/"egress ring · OrderPlan<br/>(engine)"/]:::kEngine
    subgraph signp["sign · synchronous (CPU only)"]
        direction TB
        tr["translate →<br/>L1Action"]:::kVenue
        sg("AgentWallet::sign_l1<br/>action_hash · EIP-712 · Nonce/WallClock"):::kVenue
        req(["ExchangeRequest<br/>{action, nonce, r,s,v}"]):::kVenue
    end
    ch[/"bounded channel<br/>async↔sync seam"/]:::kVenue
    subgraph sendp["send · asynchronous — ActionSender"]
        direction TB
        ws("WS post · ≤100 inflight"):::kVenue
        rest("REST /exchange · fallback"):::kVenue
    end
    hl["Hyperliquid /exchange"]:::kVenue
    dms("DeadMansSwitch<br/>scheduleCancel refresh"):::kVenue
    mw("MasterWallet::approve_agent<br/>user-signed · operator, once"):::kVenue
    sdk(["Python SDK<br/>golden vectors"]):::kVenue

    egr --> tr --> sg --> req --> ch
    ch --> ws --> hl
    ws -. "unhealthy" .-> rest --> hl
    dms -->|"ScheduleCancelAction"| sg
    mw -. "mints the agent (once)" .-> hl
    sg -. "byte-for-byte" .-> sdk

    class sdk kGhost

    classDef kBase fill:#e3e6ea,stroke:#5f6368,color:#102a43;
    classDef kSub fill:#b2dfdb,stroke:#00897b,color:#102a43;
    classDef kVenue fill:#d1c4e9,stroke:#5e35b1,color:#102a43;
    classDef kDecide fill:#c8e6c9,stroke:#2e7d32,color:#102a43;
    classDef kExec fill:#ffe0b2,stroke:#ef6c00,color:#102a43;
    classDef kEngine fill:#bbdefb,stroke:#1565c0,color:#102a43;
    classDef kSim fill:#f8bbd0,stroke:#c2185b,color:#102a43;
    classDef kApp fill:#fff3b0,stroke:#f9a825,color:#102a43;
    classDef kResearch fill:#d7ccc8,stroke:#6d4c41,color:#3e2723;
    classDef kHot stroke-width:3px;
    classDef kGhost stroke-dasharray:4 3;
```

---

## 9. Runtime task topology (the hybrid runtime)

Who runs where, and the only wires between them (ADR-0001, [RUNTIME §1](./RUNTIME.md)). Where §2
draws the _stages of one tick_, this draws the _process model that hosts them_. The decision hot path
is **one core-pinned `std::thread`** busy-spinning `Spinner::tick` (thick border); everything else is
**tokio** control-plane tasks (async, rounded, `hyperliquid`-purple). The two worlds touch **only**
through lock-free SPSC rings (parallelograms, `engine`-blue): two _into_ the engine — **ingress**
(market data + own fills) and **feedback** (`Assign` inventory from the poll, `Reject` from the
sender) — and one _out_, **egress** (`OrderPlan`s). The engine never `.await`s and no task ever blocks
on it; a full ring is backpressure, never a stall.

Three details the code makes real: the spinner drains **feedback before ingress** each tick (a
rejected rung re-places in the same fold); the **feedback ring has two producers** (poll + sender)
serialized behind a mutex, off the hot path; and **one** task owns `Execution` (single nonce cursor)
— it drains egress _and_ re-arms the `scheduleCancel` dead-man. The loop closes through the venue:
plans → sign → WS `post` → fills/positions back in. Telemetry leaves the hot path wait-free as an
`IterSample` to the `vitals` drain (grey), off the data flow.

```mermaid
flowchart LR
    hl["Hyperliquid<br/>WS · REST"]:::kVenue

    subgraph cp["tokio control plane · multi-thread runtime (async)"]
        direction TB
        reader("Reader task<br/>WS feed + own fills"):::kVenue
        poll("poll task · 3s<br/>clearinghouseState"):::kVenue
        submit("submit task<br/>drain egress + dead-man<br/>Execution · one nonce"):::kVenue
        sender("ActionSender task<br/>WS post · ≤100 inflight"):::kVenue
        serve("vitals::serve<br/>/metrics · HDR drain"):::kBase
    end

    subgraph et["core-pinned std::thread (sync hot path)"]
        eng["engine thread · busy-spin<br/>Spinner::tick → Pipeline fold"]:::kEngine
    end

    ingress[/"ingress ring"/]:::kEngine
    feedback[/"feedback ring · 2 producers"/]:::kEngine
    egress[/"egress ring"/]:::kEngine
    chan[/"action channel<br/>bounded mpsc"/]:::kVenue

    hl -->|"L2 · BBO · trades · funding · fills"| reader
    reader -->|push| ingress --> eng
    poll -->|"Assign(asset, szi)"| feedback
    sender -->|"Reject(cloid)"| feedback
    feedback --> eng
    eng -->|"OrderPlan / instrument"| egress --> submit
    submit -->|"signed ExchangeRequest"| chan --> sender
    sender -->|"WS post / REST"| hl
    hl -->|"clearinghouseState"| poll
    eng -->|"IterSample"| serve

    class eng kHot
    style cp fill:none,stroke:#9e9e9e;
    style et fill:none,stroke:#1565c0;

    classDef kBase fill:#e3e6ea,stroke:#5f6368,color:#102a43;
    classDef kSub fill:#b2dfdb,stroke:#00897b,color:#102a43;
    classDef kVenue fill:#d1c4e9,stroke:#5e35b1,color:#102a43;
    classDef kDecide fill:#c8e6c9,stroke:#2e7d32,color:#102a43;
    classDef kExec fill:#ffe0b2,stroke:#ef6c00,color:#102a43;
    classDef kEngine fill:#bbdefb,stroke:#1565c0,color:#102a43;
    classDef kSim fill:#f8bbd0,stroke:#c2185b,color:#102a43;
    classDef kApp fill:#fff3b0,stroke:#f9a825,color:#102a43;
    classDef kResearch fill:#d7ccc8,stroke:#6d4c41,color:#3e2723;
    classDef kHot stroke-width:3px;
    classDef kGhost stroke-dasharray:4 3;
```

---

## 10. The operator path (fund → authorize → run)

How an empty wallet becomes a live bot ([OPERATIONS.md](./OPERATIONS.md)). Two tools, one seam:
**cast** owns Arbitrum custody + on-chain (uncoloured nodes — external to navier); **navier** (`app`,
yellow) signs the Hyperliquid actions; the venue is purple. The master key lives in a `cast` keystore
and is decrypted for exactly one call (`approveAgent`); the bot then runs on the low-privilege agent
key (trades, cannot withdraw). The **mainnet deposit is the gate** that unlocks the testnet faucet.

```mermaid
flowchart TB
    subgraph ext["external — not navier (cast owns custody + on-chain)"]
        direction TB
        cb["CEX (Coinbase)<br/>→ USDC + ETH on Arbitrum"]
        ks(["cast keystore<br/>master key · encrypted"])
        br["Bridge2 · Arbitrum<br/>USDC transfer"]
    end
    subgraph nav["navier · app CLI"]
        direction TB
        agt["navier agent --agent-address<br/>approveAgent · master-signed"]:::kApp
        fau["navier faucet<br/>claimDrip · unsigned"]:::kApp
        trd["navier trade<br/>live MM loop · agent-signed"]:::kApp
    end
    hl["Hyperliquid<br/>account + /exchange"]:::kVenue

    cb -->|"withdraw · Arbitrum network"| ks
    ks -->|"cast send: USDC → Bridge2"| br
    br -->|"mainnet deposit — unlocks faucet"| hl
    ks -->|"decrypt master · one call"| agt
    agt -->|"authorizes agent key"| hl
    fau -->|"1,000 mock USDC · testnet"| hl
    hl -->|"funded + agent live"| trd
    trd -->|"agent-signed orders"| hl

    classDef kBase fill:#e3e6ea,stroke:#5f6368,color:#102a43;
    classDef kSub fill:#b2dfdb,stroke:#00897b,color:#102a43;
    classDef kVenue fill:#d1c4e9,stroke:#5e35b1,color:#102a43;
    classDef kDecide fill:#c8e6c9,stroke:#2e7d32,color:#102a43;
    classDef kExec fill:#ffe0b2,stroke:#ef6c00,color:#102a43;
    classDef kEngine fill:#bbdefb,stroke:#1565c0,color:#102a43;
    classDef kSim fill:#f8bbd0,stroke:#c2185b,color:#102a43;
    classDef kApp fill:#fff3b0,stroke:#f9a825,color:#102a43;
    classDef kResearch fill:#d7ccc8,stroke:#6d4c41,color:#3e2723;
    classDef kHot stroke-width:3px;
    classDef kGhost stroke-dasharray:4 3;
```

---

## 11. Parametrization — the degrees of freedom

Every tunable knob the live loop runs with, where it lives, and **who sets it**. Two TOMLs, split on
exactly that axis:

- **`trade.toml` — discretionary.** Operator *policy*: how wide to quote, how much inventory to carry,
  what universe, how aggressively to re-arm the dead-man's switch. No "correct" value — a choice.
  Hand-set. Deserialized into `TradeConfig` ([app/src/trade_config.rs](../crates/app/src/trade_config.rs)).
- **`calibration.toml` — fitted.** Parameters the *market* decides: `rho`, VPIN bucket sizes, sigma
  halflives, OFI β/window. Per [ADR-0003](./DECISIONS.md) these are **outputs of the `research` crate**
  over the recorded lake — the current file is generated from a week-long fit (VPIN buckets, OFI β with
  `r2`/`n` per asset), not hand-tuned. Deserialized into `Calibration`
  ([app/src/calibration.rs](../crates/app/src/calibration.rs)).

The `app` structs are serde bridges; each `f64` is converted **once at startup** to a fixed-point
newtype (`Pxx`/`Qty`/`Notional`, CONVENTIONS §1) so no `f64` reaches the order path. The newtype
param objects below are what flow into the hot path.

> **`rungs` ≠ `levels`.** `[strategy].rungs` is how many ladder steps the MM places **per side**
> (`MmParams`, discretionary). `[multi_level].levels` is how many order-book depth levels the
> **signals consume** (`SubstrateConfig`, fitted). Same intuition, different module, **not coupled** —
> the shared word was a trap, now disambiguated.

| module (crate) | param struct | DoF | source · set by |
| --- | --- | --- | --- |
| **strategy/mm** | `MmParams` | `half`, `step`, `rungs`, `size`, `skew` | `[strategy]` · **discretionary** |
| **allocator** | `Budget` | `max_levels`, `max_notional` | `[budget]` · **discretionary** |
| **risk** | `Limits` | `price_band_bps`, `max_level_qty`, `max_level_notional`, `q_max` | `[risk]` · **discretionary** |
| **oms** | `Oms` | `price_tol`, `qty_tol` | `[oms]` · **discretionary** |
| **signal/substrate** | `SubstrateConfig` | `levels`, `rho`, vpin buckets, `vpin_window`, 3× halflife, `ofi_window` | `calibration.toml` · **fitted (research)** |
| **engine/control** | `DeadMan` | `enabled`, `lead_ms`, `refresh_secs` | `[dead_man]` · **derived** (HL idle timeout) |
| **universe** | `coins` | the quoted set | `coins` · **discretionary** (risk-reviewed) |

The **fee-relevant** subset is small: `half`/`step` (edge captured per round-trip) and
`price_tol`/`qty_tol` (requote churn). Those four decide whether realized spread clears ~2× maker fee.

```mermaid
%%{init: {'flowchart': {'rankSpacing': 80, 'nodeSpacing': 14}}}%%
flowchart LR
    subgraph fit["calibration.toml — fitted · research-owned"]
        direction TB
        c_ml["[multi_level]"]:::kSub
        c_sh["[sigma_halflife_secs]"]:::kSub
        c_w["[windows]"]:::kSub
        c_vb["[vpin_bucket_usd]"]:::kSub
    end

    subgraph disc["trade.toml — discretionary · operator policy"]
        direction TB
        s_strat["[strategy]"]:::kDecide
        s_budget["[budget]"]:::kDecide
        s_risk["[risk]"]:::kDecide
        s_oms["[oms]"]:::kExec
        s_dead["[dead_man]"]:::kEngine
        s_coins["[coins]"]:::kApp
    end

    sub(["<b>SubstrateConfig</b><br/>levels·rho·vpin·halflives·ofi"]):::kSub
    mm(["<b>MmParams</b><br/>half·step·rungs·size·skew"]):::kDecide
    bud(["<b>Budget</b><br/>max_levels·max_notional"]):::kDecide
    lim(["<b>Limits</b><br/>band·qty·notional·q_max"]):::kDecide
    oms(["<b>Oms</b><br/>price_tol·qty_tol"]):::kExec
    dms(["<b>DeadMan</b><br/>enabled·lead·refresh"]):::kEngine
    uni(["<b>Universe</b><br/>coin set"]):::kApp

    c_ml --> sub
    c_sh --> sub
    c_w --> sub
    c_vb --> sub
    s_strat --> mm
    s_budget --> bud
    s_risk --> lim
    s_oms --> oms
    s_dead --> dms
    s_coins --> uni

    style disc fill:#fff3b0,stroke:#f9a825,color:#102a43;
    style fit fill:#d7ccc8,stroke:#6d4c41,color:#3e2723;

    classDef kBase fill:#e3e6ea,stroke:#5f6368,color:#102a43;
    classDef kSub fill:#b2dfdb,stroke:#00897b,color:#102a43;
    classDef kVenue fill:#d1c4e9,stroke:#5e35b1,color:#102a43;
    classDef kDecide fill:#c8e6c9,stroke:#2e7d32,color:#102a43;
    classDef kExec fill:#ffe0b2,stroke:#ef6c00,color:#102a43;
    classDef kEngine fill:#bbdefb,stroke:#1565c0,color:#102a43;
    classDef kSim fill:#f8bbd0,stroke:#c2185b,color:#102a43;
    classDef kApp fill:#fff3b0,stroke:#f9a825,color:#102a43;
    classDef kResearch fill:#d7ccc8,stroke:#6d4c41,color:#3e2723;
    classDef kHot stroke-width:3px;
    classDef kGhost stroke-dasharray:4 3;
```

The `research → calibration.toml` edge is the point: the fitted file is **generated**, closing the
loop to the parity story (CONVENTIONS §5.8). Discretionary knobs have no such upstream — a human owns
them.
