# Diagrams — the system at a glance

The visual map of `navier`: how the crates layer, how one tick flows, where the trait seams
are, and how the signal substrate composes. Prose specs live in the docs indexed by
[`CLAUDE.md`](../CLAUDE.md) §4.2; this file is the picture. Keep it in sync when structure
changes.

---

## 1. Crate dependency DAG

Acyclic, rooted at `base`; the engine/sim program against `venue` traits, never against
`hyperliquid`. Edges point **dependent → dependency**. Every crate also depends on `base`
(the root); those edges are omitted for clarity, as are `app`'s edges to the mid-layer crates
(`app` depends on **all** of them — it is the only crate that may name `hyperliquid`).

```mermaid
graph TD
    app["app — composition root + binaries"]
    app --> engine & sim & hyperliquid
    engine --> venue & book & signal & strategy & risk & oms
    sim --> venue & book & signal & strategy & risk & oms & record
    hyperliquid --> venue & book
    strategy --> signal
    risk --> signal
    signal --> book
    oms --> venue
    record --> venue
    book --> base
    venue --> base
    base["base — domain vocabulary (root)"]
```

---

## 2. The engine spin loop (hot path)

One tick, on the core-pinned engine thread, allocation-free in steady state (RUNTIME §3). Each
stage's owning crate is in parentheses; `engine::Pipeline` orchestrates.

```mermaid
flowchart LR
    ring["ingress ring"] --> s12["1-2 reconstruct book (book)"]
    s12 --> s3["3 signals → FeatureSnapshot (signal)"]
    s3 --> s4["4 inventory ← own fills (engine)"]
    s4 --> s5["5 strategies → IntentBuf (strategy)"]
    s5 --> s6["6 Allocator → TargetBook (strategy)"]
    s6 --> s7["7 RiskGate → approved book (risk)"]
    s7 --> s8["8 OMS diff → OrderPlan (oms)"]
    s8 --> egr["egress ring → sign + send (control plane)"]
```

---

## 3. Trait seams → impls

Every pluggable policy/decision/dependency is a trait with a default impl (CONVENTIONS §11);
plain data stays concrete. Trait (owning crate) on the left, impls on the right.

```mermaid
graph LR
    Clock["Clock / WallClock (base)"] --> TSC["TSC (prod)"] & ManualClock & VirtualClock["VirtualClock (sim)"]
    Venue["MarketDataSource / ExecutionSink / AccountState (venue)"] --> HL["hyperliquid (live)"] & JournalSource["JournalSource (sim)"]
    Strategy["Strategy (strategy)"] --> MicropriceMaker["MicropriceMaker (placeholder)"] & MM["MM / CARRY / PREDICTION (future)"]
    Allocator["Allocator (strategy)"] --> Portfolio
    ConflictPolicy["ConflictPolicy (strategy)"] --> SumMerge
    RiskCheck["RiskCheck (risk)"] --> PriceBand & FatFinger & ReduceOnly & InventoryCap & MinNotional
    Cdf["Cdf (signal)"] --> StandardNormal & StudentT["Student-t (future)"]
    LevelWeights["LevelWeights (signal)"] --> ExpDecay
    VolEstimator["VolEstimator (signal)"] --> EwmaVol
    FillModel["FillModel (sim)"] --> MakerFill["MakerFill (conservative)"] & ImmediateFill["ImmediateFill (optimistic)"]
    FeeModel["FeeModel (sim)"] --> Fees
    LatencyModel["LatencyModel (sim)"] --> Latency
```

---

## 4. The signal substrate

`signal::Substrate` owns per-instrument book reconstruction + the accumulators, and
materializes the two per-tick buffers a `FeatureSnapshot` borrows. The closed-form `Fair`
(microprice/mid/spread/imbalance) and the derived `Features` (the stateful signals). Three
internal policy seams are marked.

```mermaid
flowchart TD
    cfg["SubstrateConfig — per-asset (VPIN bucket by AssetId)"]
    subgraph Substrate["signal::Substrate"]
        subgraph AssetSignals["per AssetId — AssetSignals"]
            Book
            Cvd
            MultiOfi["MultiOfi · LevelWeights seam"]
            Vpin["Vpin · Cdf seam"]
            Sigma["Sigma · VolEstimator seam"]
            FundingCtx
        end
    end
    cfg --> Substrate
    Substrate -->|materialize at t| fairbuf["Fair buffer (closed-form)"]
    Substrate -->|materialize at t| featbuf["Features buffer (derived)"]
    fairbuf --> snap["FeatureSnapshot (read-only, by AssetId)"]
    featbuf --> snap
    snap --> consumers["strategies + risk read by AssetId"]
```

---

## 5. Live == sim parity

The engine and the replay harness fold events through the **same** `Substrate` — so signals
are identical live and in backtest by construction, not by coincidence (ADR-0003). This is the
whole point of the replay-parity gate.

```mermaid
flowchart TD
    live["live HL WS → hyperliquid::Reader"] --> eng["engine::Pipeline"]
    rec["recorded journal → sim::JournalSource + VirtualClock"] --> rep["sim::Replay"]
    eng --> Substrate["signal::Substrate — one folding implementation"]
    rep --> Substrate
    Substrate --> eng2["live: → OrderPlan"]
    Substrate --> rep2["replay: → FeatureRow trajectory"]
    eng2 -. equal within ε_sig .-> rep2
```
