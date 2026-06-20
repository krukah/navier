# Research & Backtesting (Rust)

> Canon: see the design canon and [../GLOSSARY.md](./GLOSSARY.md). Siblings: [./RUNTIME.md](./RUNTIME.md), [./HYPERLIQUID.md](./venue/HYPERLIQUID.md), [./FRAMEWORK.md](./strategy/FRAMEWORK.md), [./MARKET_MAKING.md](./strategy/MARKET_MAKING.md), [./SIGNALS.md](./SIGNALS.md), [./RISK.md](./RISK.md), [./OMS.md](./OMS.md).
>
> **Amended 2026-06-19 (ADR-0003).** Research was originally polyglot (Python/Polars). It is now a single offline Rust crate, `research` — one toolchain, one definition per signal. References to "Python/Polars research" below are historical; the mechanism is the same (read the recorded format + signal definitions), only the language changed.

## 0. Thesis

Rust owns live execution, market-data recording, **and** research/calibration. The live decision path must be deterministic and low-jitter; the research path must be faithful to it. Keeping both in one language removes the second drift surface a language split would add — there is one definition of every signal, not two. The seam is **the recorded on-disk format plus the signal/feature definitions** — those two artifacts are the contract, and **live/sim/research parity** is the invariant that contract exists to enforce.

The `research` crate is a DAG leaf (`base`, `record`) carrying the heavy offline deps (`polars` for the Parquet lake, `duckdb` for the requester-pays S3 read). `app` does not depend on it, so the live binary never compiles them — the same discipline that keeps columnar/DB code off the latency path. Its binary is `navier-research` (`calibrate`, `transcode`, `scan`, `vpin`, `microprice`).

The framing from the canon holds throughout: the venue is reached over WebSocket/REST across the public internet, so RTT to the matching engine dominates the wire. Research therefore does not chase nanoseconds. It chases **faithfulness** — a signal computed in a notebook on recorded data must equal the same signal computed live in the engine spin loop, bit-for-bit where the type system allows, and within a documented tolerance where floating-point reduction order does not. A backtest that is not faithful is a number generator, not a research tool.

Three flows, one set of types:

```mermaid
flowchart TB
    types["base domain types<br/>Pxx / Qty / AssetId / Cloid / timestamps / Clock"]

    subgraph LIVE["LIVE (Rust)"]
        live["engine + real venue feeds<br/>record writes the format"]
    end
    subgraph SIM["SIM (Rust)"]
        sim["sim replays recorded/synthetic data<br/>through the SAME signal/strategy/risk/oms paths"]
    end
    subgraph RES["RESEARCH (Rust · research crate)"]
        res["reads recorded format · calibrates over recorded Rust signal output<br/>polars lake + duckdb S3, offline only"]
    end

    types --> live & sim & res
    live -->|"recorded format (the contract)"| sim
    live -->|"recorded format + Rust signal output"| res
    sim <-->|"parity: same inputs → same intents"| res
```

The recorder is the hinge. Everything downstream — sim fidelity, research validity, parity testing — depends on the recorder capturing enough state, at enough resolution, with enough timestamp discipline, to deterministically reconstruct books and signals after the fact.

---

## 1. The recorder (record)

`record` owns the market-data + own-order-event recorder and the versioned, self-describing on-disk format. It depends only on `base` and `venue` (it records normalized, venue-agnostic events in core vocabulary, not raw Hyperliquid wire frames). Two hard constraints from the canon shape every decision here:

1. **Recording must not perturb the hot path.** Events are drained to disk off the control plane / a dedicated low-priority thread — never inside the engine spin loop. The engine's only recording cost is a non-blocking push of an already-normalized event onto a ring it was going to push anyway (the ingress fan-out), or a tee at the control-plane normalization stage. The recorder is a _consumer_, never a producer of back-pressure into the engine.
2. **The format is the research contract.** Versioned, self-describing, forward/backward compatible, read by the `research` crate (journal via `record`, lake via `polars`). If the format drifts silently, every backtest and parity claim built on older data is quietly invalidated.

### 1.1 What is captured

The recorder captures everything needed to deterministically reconstruct the book and recompute every signal in [./SIGNALS.md](./SIGNALS.md), plus our own order lifecycle so sim can replay our actions and fills:

| Category                | Events                                                                                                      | Why captured                                                                                                                                                                                                                             |
| ----------------------- | ----------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Book**                | L2 snapshot (`isSnapshot`) + L2 diffs                                                                       | Reconstruct the full book deterministically in `book`; microprice, imbalance, OFI all derive from this. The opening snapshot is mandatory or the diff stream is uninterpretable.                                                         |
| **BBO**                 | best bid/offer updates                                                                                      | Cheap top-of-book stream; lets sim/research reconstruct spread/mid without replaying full L2 when a coarse view suffices.                                                                                                                |
| **Trades**              | public prints (px, sz, side/aggressor, time)                                                                | Signed trade-flow / CVD, VPIN volume buckets, realized-spread / adverse-selection labeling.                                                                                                                                              |
| **Funding / asset-ctx** | `activeAssetCtx`: funding rate, oracle px, mark px, open interest, premium                                  | CARRY reservation pricing and funding accrual in sim. Funding is **hourly on the oracle price** (not 8h, not mark) — capture oracle _and_ mark separately, never conflate (see [../GLOSSARY.md](./GLOSSARY.md), "Mark vs oracle price"). |
| **Our orders**          | order placements/cancels/modifies we emitted (OrderPlan → wire), `orderUpdates` acks/rejects                | Replay our own resting orders in sim; reconstruct OMS believed-state; measure ack latency.                                                                                                                                               |
| **Our fills**           | `userFills` (px, sz, fee, liquidation flag, crossed/maker, builder fee), `userEvents`                       | Realized PnL, fee accounting (maker rebate vs taker), fill-model calibration, adverse-selection measurement.                                                                                                                             |
| **Cross-venue**         | leading-venue microprice / BBO / trades for lead-lag instruments                                            | PREDICTION's cross-venue lead-lag signal is an _external_ input; if it is not recorded it cannot be replayed, and any backtest of prediction is fiction. The recorder must subscribe to and capture these feeds too.                     |
| **Control-plane state** | connect/disconnect/resubscribe/resync events, `scheduleCancel` fires, rate-limit governor state transitions | Sim and post-mortem need to know when we were _blind_ (disconnected) or _defensive_ (widened on connectivity loss) — fills during those windows are not representative.                                                                  |

### 1.2 Timestamps — three clocks, every event

Per the canon's time-and-clocks model, every recorded event carries **three** time references so ordering can be reconstructed deterministically and latency decomposed:

- **Monotonic engine timestamp** — TSC-backed via the injectable `Clock` (quanta in prod). The ordering authority _inside our box_. Read at the point of normalization, syscall-free. Valid as a cross-event ordering key only because engine/control-plane threads are core-pinned and the CPU has invariant TSC.
- **Wall clock (unix ns/ms)** — captured at the edge. The only clock comparable across process restarts and across machines; used to align with external/cross-venue data and to anchor monotonic deltas to absolute time (minstant `Anchor`-style conversion done at the recording edge, never in the hot loop).
- **Venue-supplied time** — the timestamp the exchange stamped on the event. Lets us measure one-way feed delay (`wall_recv − venue_time`) and is the only clock that orders venue-internal events consistently with the matching engine's own view.

Storing all three is non-negotiable: monotonic for intra-box ordering and jitter analysis, wall for cross-source alignment and replay-across-restart, venue for feed-latency decomposition and matching-engine-consistent ordering. Sim's virtual `Clock` is driven from the recorded monotonic stream so replay reproduces the exact tick boundaries the engine saw live.

### 1.3 On-disk format — decision

**Two-tier layout. Hot path writes a length-prefixed framed binary log (the _journal_); an offline compaction step transcodes journals to Parquet (the _lake_) for research.**

Rationale — the write side and the read side have opposite priorities, so serve them with different formats rather than compromising on one:

- **Write side (journal): length-prefixed framed binary, append-only.** The recorder drain wants cheap, sequential, allocation-light appends and _zero_ schema negotiation per event. Each record is `[u32 len][u8 type_tag][u8 schema_version][payload]` where the payload is a fixed-layout `#[repr(C)]` POD for fixed events (BBO, trade, funding) or a length-delimited body for variable events (L2 diffs). A frame header per segment carries format version, instrument set, monotonic/wall anchor pair, and a content hash. This is crash-tolerant (truncate the trailing partial frame on recovery), streamable, and never blocks the drain on a columnar encoder. It is _not_ the research format — it is the durable capture format.
  - Encode bodies with a zero-copy framing crate (rkyv-style archived structs, or bincode/postcard for the POD variants) — chosen so a reader can mmap a segment and view records without per-record heap allocation. TODO-VERIFY: exact framing crate and whether rkyv's versioning story is strong enough vs. an explicit per-type `schema_version` byte (leaning explicit version byte regardless, so the format is self-describing independent of the codec).
- **Read side (lake): Parquet, columnar, partitioned.** Research is overwhelmingly columnar scans — "give me every trade and BBO for SOL on 2026-06-12, compute OFI". Parquet gives Polars predicate/projection pushdown, per-column compression (delta-encoded timestamps, dictionary-encoded sides/asset ids, byte-stream-split or delta for prices), and lazy out-of-core scans. Polars reads Parquet natively and fast; this is the path of least resistance for the Python layer and the broad ecosystem standard.

Why not pick one:

- _Parquet-only_ would force a columnar encoder onto (or near) the live drain — row-group buffering, compression, and dictionary building add jitter and memory pressure exactly where we promised not to, and a crash mid-row-group risks losing a buffered group. Parquet is a _batch_ format, wrong for low-latency append.
- _Binary-journal-only_ would make the research layer reimplement framing, schema versioning, and columnar projection in Python — slow, brittle, and a parity hazard (two decoders of the same bytes drift).

The transcode (journal → Parquet) is a deterministic, replayable, idempotent offline job. It is also the natural place to _derive and materialize the reconstructed book state and the Rust-computed signal outputs_ (§4.3) so research reads signal outputs rather than reimplementing hot-path-only signals.

> **SKETCH** — recorder surface and frame shape (illustrative, not binding):
>
> ```rust
> // record
> pub trait Recorder {
>     /// Non-blocking; called off the control plane, never in the spin loop.
>     fn record(&self, ev: &RecordedEvent<'_>);
>     fn flush(&self) -> Result<(), RecordError>;
> }
>
> #[non_exhaustive]
> pub enum RecordedEvent<'a> {
>     L2Snapshot(&'a L2Snapshot),       // mandatory segment opener / resync
>     L2Diff(&'a L2Diff),
>     Bbo(Bbo),                          // Copy POD
>     Trade(Trade),                      // Copy POD
>     AssetCtx(AssetCtx),                // funding rate, oracle px, mark px, OI, premium
>     OwnOrder(&'a OwnOrderEvent),       // our place/cancel/modify + ack/reject
>     OwnFill(OwnFill),                  // userFills row
>     CrossVenue(&'a CrossVenueTick),    // leading-venue microprice/BBO/trade
>     Control(ControlEvent),             // connect/disconnect/resync/scheduleCancel/ratelimit
> }
>
> // Every event carries all three clocks at the type level.
> pub struct Stamps { pub mono: MonoNanos, pub wall: WallNanos, pub venue: Option<VenueNanos> }
>
> // On-disk journal frame: [u32 len][u8 type_tag][u8 schema_version][payload..]
> // Segment header: { format_version, instruments, mono_anchor, wall_anchor, content_hash }
> ```

### 1.4 Data-lake directory layout

Partition by purpose, then by instrument, then by UTC date (and hour for high-rate streams). Hive-style key=value partitioning so Polars/`scan_parquet` glob and pushdown work without a catalog:

```
data/
  journal/                               # tier 1: raw framed binary, capture-time, append-only
    session=2026-06-12T00-00-00Z/
      seg-000000.journal
      seg-000001.journal
      MANIFEST.json                      # format_version, instruments, clock anchors, segment hashes
  lake/                                  # tier 2: Parquet, transcoded, research-facing
    market_data/
      stream=l2/      asset=SOL/ dt=2026-06-12/ hour=14/ part-000.parquet
      stream=bbo/     asset=SOL/ dt=2026-06-12/ part-000.parquet
      stream=trades/  asset=SOL/ dt=2026-06-12/ part-000.parquet
      stream=asset_ctx/ asset=SOL/ dt=2026-06-12/ part-000.parquet
    cross_venue/
      venue=binance/ stream=bbo/ symbol=SOLUSDT/ dt=2026-06-12/ part-000.parquet
    own/
      orders/  dt=2026-06-12/ part-000.parquet      # our OrderPlans + acks/rejects
      fills/   dt=2026-06-12/ part-000.parquet       # userFills
      events/  dt=2026-06-12/ part-000.parquet       # control-plane state transitions
    signals/                              # tier 2b: Rust-computed signal outputs (parity anchor, §4.3)
      sig=microprice/ asset=SOL/ dt=2026-06-12/ part-000.parquet
      sig=ofi/        asset=SOL/ dt=2026-06-12/ part-000.parquet
  _schemas/
    format_v1.json   format_v2.json       # self-describing schema registry, one per format_version
```

Conventions:

- **UTC everywhere.** Date/hour partitions are UTC `dt`/`hour` derived from the **wall** clock. (Funding and `scheduleCancel`'s 10-fires-per-UTC-day limit are UTC; keeping partitions UTC avoids a class of off-by-one bugs.)
- **`asset=` is the `AssetId` symbol**, validated against the HL meta universe at record time (per ADR-0005, the universe is config-driven, never hard-coded).
- **One `format_version` per session**, recorded in `MANIFEST.json` and in every frame's `schema_version` byte; `_schemas/format_vN.json` documents the layout so a reader can self-describe without the Rust source.
- The `journal/` tier is the source of truth and may be retained cold; `lake/` is derived and rebuildable from journals by re-running the (deterministic) transcode.

---

## 1.5 Historical archive ingestion (third data tier) — BUILT (HL official L2)

Self-recording the live WS (§1) gives fidelity and is the **only** valid input to the parity gate (§4.2) — it tests our own capture→replay path against itself. It does **not** give _scale_: a calibration like the OFI impact slope `β` (SIGNALS §4.4) wants thousands of intervals, and dribbling out live captures is the slow way there. Public historical archives are the scale play. This tier ingests them for **calibration only**; parity stays self-recorded.

**The resolution rule (decides which source serves which signal).** A signal's data need is set by its time resolution:

| Calibration target                            | Needs                    | Archive fit                                             |
| --------------------------------------------- | ------------------------ | ------------------------------------------------------- |
| OFI `β`/R² (§4.4), microprice `g(I,S)` (§2.3) | sub-second book deltas   | only a **sub-second** L2 archive; 1-min is useless here |
| VPIN bucket `V`, CVD                          | trade/fill tape          | fills datasets — well served                            |
| realized σ, spread stats                      | mid series / candles     | 1s candles or any L2 — fine                             |
| funding carry                                 | hourly funding on oracle | `/info` `fundingHistory` REST (no S3)                   |
| live==sim parity (§4.2)                       | our normalized WS stream | **self-record only** — never archive                    |

The signal that motivated this (`β`) is the one most resolution-sensitive — the cheap archives may be too coarse for it. Hence inspect-first.

**Sources — verified schemas + cadence** (confirmed by pulling `…/20260601/12/l2Book/BTC.lz4`, requester-pays, personal AWS profile):

- **HL official archive** — `s3://hyperliquid-archive/market_data/{YYYYMMDD}/{hour}/l2Book/{coin}.lz4`. Requester-pays; LZ4-compressed newline-delimited JSON; **L2 book snapshots only** (no trades). Per-line schema (confirmed against a real file):
  ```
  { "time": <wall string>, "ver_num": <int>, "raw": { "data": { "coin": <str>, "time": <ms int>, "levels": [ [bids…], [asks…] ] } } }
  ```
  each level `{ "px": <decimal str>, "sz": <decimal str>, "n": <order count> }`; `levels[0]`=bids (≤20, high→low), `levels[1]`=asks (≤20, low→high); `coin` is in-record (no filename-as-symbol hack needed). **Cadence: ~0.5s, RESOLVED** — one BTC hour held 6 664 snapshots, inter-snapshot Δt median 539 ms (387–704 ms band). That is the **same `l2Book` channel and resolution our live recorder folds OFI from**, so it is **OFI-capable** and a β fit on archive data is directly comparable to live, not a degraded proxy. Coverage 2023-04-15 → present, updated ~monthly (latest lags ~2–3 weeks), gaps possible. Size ≈ 1.8 MB/coin/hour compressed → ~1.3 GB/coin/month → **~$0.12/coin/month** egress. Trades live separately in `s3://hl-mainnet-node-data/node_fills_by_block` (node data) — not needed for OFI/microprice (book-only); needed for CVD/VPIN.
- **Reservoir (Hydromancer)** — `s3://hydromancer-reservoir/by_dex/{dex}/…`, requester-pays, **Parquet**:
  - orderbook `…/orderbook/1m/{asset_class}/date=YYYY-MM-DD/{coin}.parquet` — cols `block_time_ms:i64`, `block_number:u64`, `bids`/`asks: list<struct<px:str, sz:str, n:u32>>` (≤20 levels). **1-minute cadence** → good for VPIN/σ context, **too coarse for OFI**.
  - fills `…/fills/perp/all/date=YYYY-MM-DD/` — cols `coin`, `price`, `size`, `side` (buy/sell), `direction`, `timestamp(ms)`, `is_liquidation`, `twap_id`, `builder`. Updated daily. **This is the CVD/VPIN source.**
  - candles `…/candles/1s/…` — 1s OHLCV (realized-σ sanity).

**Transcoder design (parity-preserving).** Calibration must run through the **same** `signal::Substrate`, never a reimplementation of the accumulators (the §4.3 contract, the whole point of §1.5 existing alongside `lake/signals`). So the pipeline is **archive → `MarketEvent` stream → `sim::Replay` → signals CSV → `navier-research calibrate`**, identical to the self-recorded path — only the source differs:

- L2 snapshot record → `MarketEvent::L2Snapshot` (px/sz decimal strings → `Pxx`/`Qty` fixed-point newtypes at the seam; reject on tick/lot violation).
- fill record → `MarketEvent::Trade` (side→aggressor); funding from `fundingHistory` REST → `MarketEvent::FundingCtx`.
- The reader slots in beside `JournalSource` as another `MarketDataSource`, merging the two streams in `t_mono`/`time` order.

**Built (shape (a)):** `hyperliquid::archive_book_event(line, asset)` decodes one archive line (`raw.data` → `WsBook`) through the **same** `normalize_book` the live feed uses — one normalization, not a parallel decoder. `navier archive <dir> <out.csv>` (in `app`, `lz4_flex` frame-decodes the `.lz4`, _not_ a live-path dep) walks `dir/{date}/{hour}/l2Book/{coin}.lz4` per coin in chronological order and folds each snapshot through `sim::Replay` in **`SnapshotFold::Update`** mode — consecutive snapshots are diffed so multi-level OFI (§4.2) accumulates (an archive is a snapshot stream with no separate BBO/diff feed, so the live `Reseed` fold would read zero flow). Output is the identical signal-output CSV schema `navier signals` emits, so `navier-research calibrate` (the `ofi_impact` fit) consumes both. OFI/microprice need only the `l2Book` files; Reservoir's Parquet supplies the trade tape (CVD/VPIN). First fits, both on the week 2026-05-26..06-01:

- **OFI `β`** — `archive` → `navier-research calibrate` `ofi_impact` over ~3.27M `l2Book` snapshots: R² 0.40/0.53/0.48 (BTC/ETH/SOL), n≈57.5k intervals/asset. Recorded with the fold caveat (a β fit on snapshot-diff OFI must run live against the same fold).
- **VPIN bucket `V`** — `navier-research vpin` (`research::reservoir`) over Reservoir's `by_dex/hyperliquid/fills/perp/all` (~8M fills), read with **DuckDB directly over requester-pays S3** (`SET s3_requester_pays=true`, region auto-detects to `ap-northeast-1`), projected/ranged so it transfers ~hundreds of MB not the ~2.5 GB of full daily files. `all` fills record **both** counterparties (buy fill + sell fill per trade), so `sum(price·size)` is 2× traded volume → halved for the one-sided ELO volume; `V = one-sided daily / 50`. The week put BTC at $46.4M vs the 600s live estimate's $88.2M — that 10-minute slice ran ~1.9× hot; ETH/SOL barely moved. Recorded in `config/calibration.toml` v4.

The funding/carry history (`/info` `fundingHistory` REST) is the remaining source, to wire when CARRY is built.

**Resolved by inspection:**

- **AWS creds + cost** — any AWS profile reaches the requester-pays bucket; egress is ~$0.12/coin/month (negligible).
- **HL official cadence** — ~0.5s sub-second, OFI-capable (above). The official archive is therefore the **primary** source for OFI `β` / microprice / σ over 3 years of history; Reservoir fills supply CVD/VPIN; `fundingHistory` REST supplies carry.

**Remaining for the build pass (TODO-VERIFY):**

- **Field encodings** — string px/sz → `Pxx`/`Qty` newtype rounding at the seam; HL `raw.data.time` (event ms) is the `t_mono`/`t_wall` source for the archive (no engine mono clock exists historically — acceptable for calibration, not for parity); Reservoir `block_time_ms` and coin-in-filename mapping → `AssetId`.
- **Build go-ahead + placement** — RESOLVED: the `.lz4`-NDJSON archive source feeds `sim::Replay` in `app` (`archive`); the Reservoir Parquet read is `duckdb` in the `research` crate (`vpin`). One toolchain, no Python pre-step.

---

## 2. The `research` crate

The research layer is the offline `research` crate (binary `navier-research`). It reads the recorded format — the tier-1 journal via the canonical `record` decoder, the `lake/` Parquet via `polars`, and the signal-output CSV `app` emits — and exists to _calibrate_ and _validate_:

- **Calibrate.** Fit the parameters the strategies in [./MARKET_MAKING.md](./strategy/MARKET_MAKING.md) and [./SIGNALS.md](./SIGNALS.md) consume: AS/GLFT `gamma`, `sigma`, `A`, `kappa`; OFI/lead-lag betas and horizons; VPIN bucket size; funding/carry weighting. Calibration is **walk-forward** with strict train/validate/test separation — no in-sample parameter selection reported as live-expected edge. Subcommands: `calibrate` (VPIN bucket + vol/spread + OFI β over a journal/signals CSV), `vpin` (Reservoir S3 refit), `microprice` (forward-drift validation of `g(I,S)`, §2.3).
- **Validate.** Recompute or read the recorded Rust signal output for a session and check it — the parity check that makes a researched parameter trustworthy enough to promote to live (§4.3). Because research and live share the one Rust definition, "validate" is a read-and-check, not a reimplementation.

Tooling that matters here:

- `transcode` (journal → Hive-partitioned Parquet _lake_) + `scan` (lazy `polars` `LazyFrame` over the lake) — predicate/projection pushdown so a day-scale scan touches only the needed columns/row groups.
- Reconstruct the book by replaying `stream=l2` ordered by the **monotonic** timestamp through `sim`/`book`, so the fold logic is the live one by construction — not a re-derivation that could drift.
- Compute returns and signal-vs-future-return relationships on the wall/monotonic grid; for asynchronous cross-venue ticks use **Hayashi–Yoshida** covariance estimation (async-tick-correct) rather than naive resampling, per the signal model.

The research layer **does not** place orders, talk to the venue, or run the live engine. Its output is two things: calibrated parameter sets (committed as versioned config, consumed by `strategy`/`risk`) and validated signal definitions (already Rust; promoted to the hot path per §5).

---

## 3. The simulator (sim)

`sim` is an event-driven backtester that replays recorded (or synthetic) data **through the same `signal` / `strategy` / `risk` / `oms` code paths used live**. It is not a parallel re-implementation; per ADR-0003 it reuses the real crates. It achieves this by:

1. Providing an **in-memory `venue` implementation** backed by recorded/synthetic data. The engine and strategies program against `venue` traits (per the crate map, `engine` does _not_ depend on `hyperliquid`), so swapping the live Hyperliquid venue for the sim venue is a composition-root choice in `app`, not a code change in the engine.
2. Driving an injected **virtual `Clock`** from the recorded monotonic stream, so the engine's notion of "now" advances exactly as it did live — same tick boundaries, same ordering, same `expiresAfter`/funding-accrual timing.
3. Feeding recorded `MarketEvent`s into the engine through the same ingress path (the SPSC ring abstraction, or a direct in-process equivalent in sim mode) so the book→signal→strategy→allocator→risk→oms→plan pipeline runs identically.

The difference between live and sim is confined to two boundaries: **where events come from** (recorded vs. live WS) and **what happens to an `OrderPlan`** (a fill model vs. a real venue). Everything between those boundaries is the same compiled code. That confinement is what makes parity provable rather than aspirational.

**BUILT.** The two boundaries are two `sim` types; the harness that clocks them lives in `app` (the only crate seeing both `engine::Pipeline` and `sim`). The visual is [DIAGRAMS §6](./DIAGRAMS.md):

- **`JournalSource`** — the _source_ boundary: a `MarketDataSource` that decodes a recorded journal into `MarketEvent`s and drives a `VirtualClock` from the recorded monotonic stamps.
- **`SimVenue<L: LatencyModel>`** — the _execution_ boundary: tracks our resting orders by `Cloid` (each with its own `FillModel`), applies an `OrderPlan` (place / cancel / batchModify, the last reusing its cloid), and on each event matches the live resting orders against the replayed trade tape, emitting `MarketEvent::OwnFill`s. Placements go live at `acts_at(now)`; matching uses a **strict `live_at < t`** gate, so an order can never fill the trade it reacted to.
- **`Ledger` + `Report`** — P&L: signed average-cost realized PnL (close-then-open on flips), hour-gated funding on the oracle, mark-to-market from `Funding`, and a sampled equity series. `Report` decomposes `total = realized + funding − fees + unrealized`, with fees on a separate line (the maker-fee sign is the canon's TODO-VERIFY), max drawdown, and a 1s-resampled Sharpe.

> **BUILT** — the boundaries, the event-driven fill seam, and the loop:
>
> ```rust
> // sim — source boundary
> pub struct JournalSource<R> { /* impl MarketDataSource; drives a VirtualClock */ }
>
> // sim — execution boundary: our resting orders matched against the trade tape
> pub struct SimVenue<L: LatencyModel> { /* resting by Cloid (FillModel each), depth/touch */ }
> impl<L: LatencyModel> SimVenue<L> {
>     fn apply_plan(&mut self, plans: &BTreeMap<AssetId, OrderPlan>, now: MonoInstant); // live @ acts_at(now)
>     fn on_event(&mut self, event: &MarketEvent, now: MonoInstant) -> Vec<MarketEvent>; // → OwnFills
> }
>
> // sim — one FillModel per resting order, driven event-by-event off the public trade tape
> pub trait FillModel {
>     fn on_trade(&mut self, aggressor: Side, exec: Exec) -> Qty; // size newly filled by this print
>     fn remaining(&self) -> Qty;
> }
> ```
>
> The closed loop (`app`, per market event in recorded order): feed the previous step's `OwnFill`s
> to the pipeline → `pipeline.on_events([event])` → `venue.apply_plan(plans)` → `venue.on_event(event)`
> → fold fills/funding/marks into the `Ledger`, carrying this step's fills to the next. v1 runs over a
> recorded **WS journal** (it carries the trade tape); the `l2Book` archive has no trades, so week-long
> runs need an archive+fills merge (§1.5 follow-on).

### 3.1 Fill modeling — queue position, latency, adverse selection

A backtest's PnL is dominated by _how it fills_, so the fill model is the single most consequential modeling choice in sim. We model three effects explicitly and conservatively (pessimistic by default — better to under-promise edge than to ship a strategy that only worked because the sim filled it for free):

**Latency.** Inject a configurable latency between `OrderPlan` emission and the venue acting on it, and between a venue event and the engine seeing it. The recorder gives us empirical distributions: `wall_recv − venue_time` for feed delay, and ack RTT from `own/orders` (place wall time → `orderUpdates` ack wall time) for action delay. Sim should sample from these recorded distributions (per-instrument, time-of-day-aware) rather than a single constant. Because **venue RTT dominates the wire** (canon framing), getting this distribution right matters far more than any internal-jitter modeling. A quote that the sim places "instantly" at a price the market already left is the classic backtest lie; latency injection is the primary defense.

**Queue position.** Without L4 (the canon notes L4 is _not_ in the first-party HL API — L2 + own `orderUpdates` only; queue-position-aware features are deferred behind an optional third-party/self-run-node feed, see [./HYPERLIQUID.md](./venue/HYPERLIQUID.md)), we cannot observe our true queue rank. Model it conservatively:

- On placement of an Alo (maker-only) order at price `p`, assume we join the **back** of the existing queue: our queue-ahead `Q_ahead = resting_size_at(p)` from the reconstructed L2 at submit time (after latency).
- A resting order fills only after enough volume executes through its level to clear `Q_ahead`. Drive this from the `trades` stream: accumulate executed size at/through `p` on our side; we fill once cumulative executed ≥ `Q_ahead` (FIFO assumption), partials allowed.
- Cancels/replaces (batchModify) reset queue position to the back of the new level — model the requote cost honestly so the strategy is penalized for churning the queue.
- This is a **deliberate lower bound** on fill probability. A queue-position upgrade requires the deferred L4/node feed; until then, document the conservatism and treat sim fill rates as pessimistic.

**Adverse selection.** The economically important effect (Glosten–Milgrom, see [../GLOSSARY.md](./GLOSSARY.md)): our maker fills are disproportionately the ones we did _not_ want — we get hit right before the price moves against us. Model it from the forward event stream, do not assume neutral fills:

- When a resting order fills in sim, mark the **realized spread** against the microprice/mid at a forward horizon: `realized_spread = side · (fill_px − mid_{t+Δ})`. Negative realized spread on filled orders is adverse selection; the fill model must reproduce it, which it does _for free_ if fills are driven by the actual recorded trade flow and book moves rather than a coin flip.
- The fill model should preferentially fill us when the book is about to move through our level (because that is exactly when real flow arrives) — i.e. fills are _endogenous_ to the recorded flow, not exogenous. This is the whole reason to replay real recorded trades rather than simulate a synthetic Poisson arrival for live-faithfulness work. (Synthetic arrival generators are reserved for stress/scenario testing, §3.2, not for edge estimation.)
- STP semantics: per the canon HL uses **expire-maker** self-trade prevention — an aggressing order matching our own resting order cancels the resting maker order, no fill, no print. The fill model must honor this so sim never books a phantom self-fill.

**Fees and funding.** Model maker rebate / taker fee with the correct sign (TODO-VERIFY base maker fee sign against the live HL schedule — flagged in the canon's open items), builder fees if used, and **hourly funding on the oracle price**: `funding_payment = position_size · oracle_px · F` accrued each funding hour from the recorded `asset_ctx` rate, where `F = avg_premium + clamp(interest − premium, ±0.0005)` capped at 4%/hr. `F > 0` ⇒ longs pay shorts. CARRY's entire edge lives in this term, so getting funding accrual exactly right in sim is load-bearing (see [./MARKET_MAKING.md](./strategy/MARKET_MAKING.md) CARRY section).

### 3.2 Synthetic scenarios

Beyond recorded replay, sim accepts synthetic `EventSource`s for situations the historical record under-samples: volatility spikes, one-sided toxic flow bursts, WS disconnect/reconnect storms, rate-limit exhaustion. These exercise the _risk and connectivity_ paths (defensive widening, kill switch, `scheduleCancel` behavior) rather than estimating edge. PnL from synthetic scenarios is not reported as expected live performance; their purpose is to prove the system does not blow out its [jitter budget](./RUNTIME.md) or its risk limits under stress.

---

## 4. Parity — the invariant

Parity is the first-class guarantee (ADR-0003, crosscutting principle "live/sim/research parity"). It has three layers, from strongest to softest, and a CI harness that enforces them.

### 4.1 Type parity (compile-time, free)

The same `base` types flow through live, sim, and the recorder. `Pxx`/`Qty`/`Notional` are fixed-point, venue-tick-aware newtypes; floating point is permitted _only_ inside signal math and is converted to tick/lot-valid newtypes before any intent leaves a strategy (canon convention). Because sim and live share these types and the same `signal`/`strategy` crates, there is no opportunity for a "the Python model used floats, the live system used something else" class of drift on the order path. This layer is free — it is a consequence of the crate DAG, not a test.

### 4.2 Replay parity (Rust live vs. Rust sim)

The strongest _behavioral_ check, and the canonical CI artifact: **replay a recorded session through `sim` and assert the produced signals/intents match what the engine produced live.**

Because the recorder captures our own `OrderPlan`s and the exact `MarketEvent` stream with monotonic timestamps, sim can be driven to the same tick boundaries the engine saw live, with the **same code**, and must therefore emit the **same `QuoteIntent`s and `OrderPlan`s**. Procedure:

1. Record a live (or paper) session: full `MarketEvent` stream + our emitted `OrderPlan`s, all three clocks.
2. Replay the `MarketEvent` stream through `sim` with the virtual clock pinned to the recorded monotonic stamps and the _same_ strategy params/config.
3. Assert: the sequence of `Snapshot`-derived signals, `QuoteIntent`s, allocator target books, risk decisions, and `OrderPlan`s matches the recorded live sequence.
4. Equality is **exact** for everything expressed in `base` integer/fixed-point types (prices, sizes, sides, intents, plans). For intermediate floating-point signal values, assert within a tight documented tolerance (`|Δ| ≤ ε_sig`) since reduction order can differ between batched-live and replayed-sim accumulation. Any exact-type mismatch is a **parity bug** and fails CI; any float drift beyond `ε_sig` is investigated before it is accepted.

This harness lives in `sim` (per the crate map: "Parity test harness (replay → assert signals/intents match live) lives here"). It is the regression gate that catches the day someone changes a signal and forgets the live/replay paths diverge.

### 4.3 Research parity (collapsed to one definition)

The softest layer in the original polyglot split — and the one a single language largely removes. Research and live now share the one Rust `signal` definition, so there is no second implementation to reconcile. What remains:

- **Research reads the recorded Rust signal output** (the signal-output CSV `app` emits, or `lake/signals/sig=*/`) and calibrates over it — it never recomputes the hot-path accumulators. So the calibration input _is_ the live series by construction; there is no Rust-vs-Python agreement to assert.
- **The byte-level format guarantee** that the original cross-language check provided (an independent decoder of the same bytes) is now the reproducible `reference.journal` fixture + `reference.expected.json`, checked from Rust by `sim/tests/reference_journal.rs` (counts, microprice, depth-imbalance, asset-ctx). The fixture is regenerated from code and the format pinned to `_schemas/format_vN.json`, so the codec cannot round-trip a bug silently.
- `ε_sig` still applies where research recomputes an `f64` reduction (e.g. an OLS over recorded OFI) and compares to the live series — float reduction-order tolerance only; `base` fixed-point quantities stay exact.

```
ε_sig: documented per-signal float tolerance for parity asserts.
       Exact (Δ = 0) required for all base fixed-point quantities
       (Pxx/Qty/Notional/Side/intents/plans). Tolerance applies only
       to intermediate f64 signal values where accumulation order differs.
       TODO-VERIFY: set per-signal ε_sig empirically during signal bring-up.
```

---

## 5. The handoff: candidate signal → hot-path signal

A signal earns its way onto the hot path. The lifecycle (one language throughout):

1. **Prototype in `research`.** Express the candidate over recorded data — a `navier-research` subcommand or a throwaway helper in the crate. Measure predictive content (OFI→Δmid `ΔP ≈ β·OFI`, lead-lag cross-correlation, CVD vs. forward return) with walk-forward validation.
2. **Specify.** Write the definition down precisely: inputs (which streams, which book levels), state (accumulator windows, decay, volume-clock buckets), output type, and the exact reduction. The spec belongs in [./SIGNALS.md](./SIGNALS.md).
3. **Implement in `signal`.** Allocation-free, runs in the engine spin loop, writes into the `Snapshot`. This is the single definition — `research` consumes its recorded output rather than carrying its own.
4. **Record the output.** Add the signal to the signal-output CSV / `lake/signals/` via the transcode so it becomes the authoritative series research calibrates against.
5. **Validate (§4.3).** Confirm the recorded series behaves as the prototype expected on a held-out session; where research recomputes an `f64` reduction, agree within `ε_sig`.
6. **Calibrate and gate.** Fit consuming-strategy params (gamma/kappa/beta/...) in `research`, commit as versioned config, and let the replay-parity harness (§4.2) guard against future drift.

The same lifecycle in reverse is forbidden: a signal must never be tuned to fit a backtest's fills and then shipped without (a) the fill model being defensible (§3.1) and (b) walk-forward out-of-sample confirmation. The fill model is conservative by design precisely so this handoff cannot launder over-fit edge into production.

---

## 6. How this serves the edge theses

- **MM** ([./MARKET_MAKING.md](./strategy/MARKET_MAKING.md)): research calibrates AS/GLFT `gamma`, `sigma`, `A`, `kappa` and the adverse-selection widening; sim's queue + adverse-selection fill model is what makes those numbers honest. A microprice-centered ladder that only profits because sim filled it without adverse selection is the failure mode the fill model exists to expose.
- **CARRY**: funding accrual in sim (hourly, oracle px) is the entire signal; the recorder's `asset_ctx` stream is the input. Parity here is mostly arithmetic — get the funding formula and accrual timing exactly right.
- **PREDICTION**: cross-venue lead-lag _must_ be recorded (`cross_venue/`) and replayed or the backtest is fiction. Hayashi–Yoshida for async ticks in research; the leading-venue microprice is an exogenous fair-value input the recorder and sim both carry.

All three compose at the intent level in the Allocator (ADR-0002/0006); sim runs the real Allocator, so composition behavior (netting, dedup, conflict resolution) is itself under replay parity.

---

## Open questions

- **TODO-VERIFY: journal codec.** rkyv (zero-copy archived) vs. bincode/postcard for journal payloads. Leaning explicit per-type `schema_version` byte regardless of codec so the format is self-describing independently of the serialization library. Benchmark decode throughput on the transcode path and mmap-read on the research path on the target box before locking in.
- **TODO-VERIFY: base maker fee sign and full fee schedule** (flagged in the canon's open items) — the sim fee model and any maker-rebate-dependent edge estimate depend on it. Confirm against the live HL fee schedule / Python SDK.
- **Per-signal `ε_sig` tolerances** (§4.3) are deferred to signal bring-up; set empirically per signal, document in [./SIGNALS.md](./SIGNALS.md). Exact equality remains mandatory for all `base` fixed-point quantities.
- **Latency-distribution model fidelity** (§3.1): start with empirical per-instrument distributions sampled from recorded `own/orders` ack RTT and feed delay; whether a parametric model (e.g. shifted-lognormal) or a richer time-of-day/volatility-conditioned model is worth it is deferred until we have enough recorded sessions to fit one.
- **Queue-position upgrade beyond the conservative FIFO-back model** depends on the deferred L4 / self-run-node feed (see [./HYPERLIQUID.md](./venue/HYPERLIQUID.md)). Until that feed exists, sim fill rates are an explicit lower bound; revisit if/when queue-aware data is available.
- **Data-lake retention and compaction cadence**: how long `journal/` is kept cold vs. how aggressively `lake/` is compacted/repartitioned (and whether hourly partitioning is needed for low-rate streams like `asset_ctx`) — operational decision deferred to the deployment doc / [./ROADMAP.md](./ROADMAP.md).
- **Synthetic scenario library scope** (§3.2): the exact catalog of stress scenarios (vol spike profiles, toxic-flow bursts, reconnect storms) and whether they live in `sim` or a separate fixtures crate — deferred to risk/runtime bring-up ([./RISK.md](./RISK.md), [./RUNTIME.md](./RUNTIME.md)).
- **Format version migration policy**: how `format_vN` → `format_vN+1` transitions are handled for already-recorded journals (re-transcode vs. multi-version readers). Self-describing `_schemas/` is the foundation; the migration procedure itself is deferred.
