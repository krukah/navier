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

| channel         | encodes             | values                                                                                                            |
| --------------- | ------------------- | ----------------------------------------------------------------------------------------------------------------- |
| **fill colour** | owning crate family | `base` · `book`/`signal` · `venue`/`hyperliquid` · `strategy`/`risk` · `oms`/`record` · `engine` · `sim` · `app` · `research`  |
| **shape**       | node role           | hexagon = trait/seam · rounded = impl · stadium = data/buffer · rectangle = module/stage · parallelogram = boundary/ring |
| **border**      | lifecycle           | thick = hot path (engine thread) · dashed = future/placeholder · plain = live & built                             |
| **dashed edge** | *not* data flow     | a parity / equivalence assertion                                                                                  |

So: all traits share the hexagon shape; all spin-loop stages share the thick hot-path border;
colour tells you which crate owns the thing in every diagram.

```mermaid
flowchart TB
    subgraph roles["shape = role"]
        direction LR
        r1{{"trait / seam"}} ~~~ r2("impl") ~~~ r3(["data / buffer"]) ~~~ r4["module / stage"] ~~~ r5[/"boundary / ring"/]
    end
    subgraph borderG["border = lifecycle"]
        direction LR
        b1["hot path"]:::kHot ~~~ b2["future / placeholder"]:::kGhost ~~~ b3["live &amp; built"]
    end
    subgraph fams["fill = crate family"]
        direction LR
        f1["base"]:::kBase ~~~ f2["book · signal"]:::kSub ~~~ f3["venue · hyperliquid"]:::kVenue ~~~ f4["strategy · risk"]:::kDecide ~~~ f5["oms · record"]:::kExec ~~~ f6["engine"]:::kEngine ~~~ f7["sim"]:::kSim ~~~ f8["app"]:::kApp ~~~ f9["research"]:::kResearch
    end
    roles ~~~ borderG
    borderG ~~~ fams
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
points *to* it — so its heavy `polars`/`duckdb` deps never reach the live binary (ADR-0003).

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
    research["research<br/>(offline · polars + duckdb)"]:::kResearch
    base["base"]:::kBase

    app --> engine & sim & hyperliquid
    engine --> venue & book & signal & strategy & risk & oms
    sim --> venue & book & signal & strategy & risk & oms & record
    hyperliquid --> venue & book
    strategy --> signal
    risk --> signal
    signal --> book
    oms --> venue
    record --> venue
    research --> record & base
    book --> base
    venue --> base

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

One tick, on the core-pinned engine thread, allocation-free in steady state (RUNTIME §3). A vertical
rectangle: the `ingress ring` feeds in at the top, the eight stages run down a 4×2 grid (read each
row left→right, the down-arrows mark the wrap), and the `egress ring` publishes at the bottom. Each
stage's owning crate is in parentheses **and** in its fill colour; `engine::Pipeline` orchestrates.
The **thick border** marks the hot path — every stage (1–8) runs on the pinned thread. The
ingress/egress **rings** (parallelograms) are the async↔sync boundary; the control plane past the
egress ring is `engine` code on the tokio side, plain-bordered.

```mermaid
flowchart TB
    subgraph rTop[" "]
        direction LR
        ing[/"ingress ring"/]:::kEngine
    end
    subgraph r1[" "]
        direction LR
        s1["1 · drain ingress<br/>(engine)"]:::kEngine --> s2["2 · apply to book<br/>(book)"]:::kSub
    end
    subgraph r2[" "]
        direction LR
        s3["3 · signals →<br/>FeatureSnapshot (signal)"]:::kSub --> s4["4 · inventory ←<br/>own fills (engine)"]:::kEngine
    end
    subgraph r3[" "]
        direction LR
        s5["5 · strategies →<br/>IntentBuf (strategy)"]:::kDecide --> s6["6 · Allocator →<br/>TargetBook (strategy)"]:::kDecide
    end
    subgraph r4[" "]
        direction LR
        s7["7 · RiskGate →<br/>approved book (risk)"]:::kDecide --> s8["8 · OMS diff →<br/>OrderPlan (oms)"]:::kExec
    end
    subgraph rEgr[" "]
        direction LR
        egr[/"egress ring"/]:::kEngine
    end
    subgraph rCP[" "]
        direction LR
        cp["sign + send (control plane)"]:::kEngine
    end
    rTop --> r1
    r1 --> r2
    r2 --> r3
    r3 --> r4
    r4 --> rEgr
    rEgr --> rCP

    class s1,s2,s3,s4,s5,s6,s7,s8 kHot;
    style rTop fill:none,stroke:none;
    style r1 fill:none,stroke:none;
    style r2 fill:none,stroke:none;
    style r3 fill:none,stroke:none;
    style r4 fill:none,stroke:none;
    style rEgr fill:none,stroke:none;
    style rCP fill:none,stroke:none;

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
owning crate (trait) or the *providing* crate (impl) — e.g. `base`'s `Clock` is grey but its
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
            Cdf{{"Cdf"}}:::kSub --> StandardNormal("StandardNormal"):::kSub & StudentT("Student-t"):::kSub
            LevelWeights{{"LevelWeights"}}:::kSub --> ExpDecay("ExpDecay"):::kSub
            VolEstimator{{"VolEstimator"}}:::kSub --> EwmaVol("EwmaVol"):::kSub
        end
        subgraph gStrat["strategy"]
            direction LR
            Strategy{{"Strategy"}}:::kDecide --> MicropriceMaker("MicropriceMaker · placeholder"):::kDecide & MM("MM"):::kDecide & CARRY("CARRY"):::kDecide & PREDICTION("PREDICTION"):::kDecide
            Allocator{{"Allocator"}}:::kDecide --> Portfolio("Portfolio"):::kDecide
            ConflictPolicy{{"ConflictPolicy"}}:::kDecide --> SumMerge("SumMerge"):::kDecide
        end
        subgraph gRisk["risk"]
            direction LR
            RiskCheck{{"RiskCheck"}}:::kDecide --> PriceBand("PriceBand"):::kDecide & FatFinger("FatFinger"):::kDecide & ReduceOnly("ReduceOnly"):::kDecide & InventoryCap("InventoryCap"):::kDecide & MinNotional("MinNotional"):::kDecide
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
materializes the two per-tick buffers a `FeatureSnapshot` borrows. The closed-form `Fair`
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
            Cvd["Cvd"]:::kSub
            MultiOfi{{"MultiOfi ·<br/>LevelWeights seam"}}:::kSub
            Vpin{{"Vpin ·<br/>Cdf seam"}}:::kSub
            Sigma{{"Sigma ·<br/>VolEstimator seam"}}:::kSub
            FundingCtx["FundingCtx"]:::kSub
        end
    end
    fairbuf(["Fair buffer<br/>(closed-form)"]):::kSub
    featbuf(["Features buffer<br/>(derived)"]):::kSub
    snap(["FeatureSnapshot<br/>(read-only, by AssetId)"]):::kSub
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
    eng2 -. equal within ε_sig .-> rep2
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

Where §5 shows *signals* are identical live vs replay, this shows the full **money path** in `sim`:
the same `engine::Pipeline` drives orders into an in-memory venue, fills come back, and a ledger
marks P&L (RESEARCH §3). `app`'s `backtest` subcommand clocks it — the only crate that sees both
`engine::Pipeline` and `sim`. `Pipeline` carries the **thick hot-path border** (it is the live
folding code, reused unchanged). The seams from §3 (`FillModel`/`FeeModel`/`LatencyModel`) plug into
the venue and ledger.

The one edge that matters most is the **loop-back** `OwnFill → Pipeline`: fills are fed on the
*next* tick, and a placement goes live at `acts_at(t)` so the **strict `live_at < t` gate** means an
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
    src -->|"market events @ t"| pipe
    pipe -->|"OrderPlan"| plan
    plan -->|"apply @ acts_at(t)"| venue
    venue -->|"OwnFill @ a crossing trade"| fill
    fill -->|"fed next tick · live_at &lt; t ⇒ no self-trade"| pipe
    fill -->|"fill px/qty + maker fee"| ledger
    src -->|"FundingCtx: hourly funding + mark"| ledger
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

The offline `research` crate (binary `navier-research`, taupe) turns recorded data into the
calibrated parameters the live `Substrate` consumes. It reads two contracts — the **tier-1 journal**
(via `record`) and the **signal-output CSV** `app` emits from the *same* `Substrate` (§5), never a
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
    sig(["signal-output CSV<br/>navier signals · archive-signals"]):::kApp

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
