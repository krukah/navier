# Engineering Conventions

This is the binding ruleset for how `navier` code is written, structured, tested, and shipped. It expands the `conventions[]` block of the design canon into enforceable rules. Where a rule is a regression gate or a CI check, it says so. Where a fact is unverified against the live venue or a fresh benchmark, it is marked **TODO-VERIFY**.

Read this alongside [../GLOSSARY.md](./GLOSSARY.md) (terminology), [./RUNTIME.md](./RUNTIME.md) (the hybrid runtime and hot-path contract), [./HYPERLIQUID.md](./venue/HYPERLIQUID.md) (wire correctness), and [./ARCHITECTURE.md](./ARCHITECTURE.md) (crate DAG). Strategy-specific rules live in [./MARKET_MAKING.md](./strategy/MARKET_MAKING.md), [./CARRY.md](./strategy/FUNDING_CARRY.md), and [./PREDICTION.md](./strategy/PREDICTION.md).

Framing reminder (ADR-0001): the venue is reached over WebSocket/REST across the public internet / AWS, so RTT to the matching engine dominates the wire. Every rule here serves **determinism, low jitter, reliability, and headroom** — never being our own bottleneck. None of it is kernel-bypass / nanosecond tick-to-trade. Do not optimize as if we were colocated in a matching engine; do optimize so the tail never blows out during a volatility burst.

All Rust shown below is a **SKETCH** — illustrative trait/type shape only, not compiled, not binding at field level (ADR-0004).

---

## 0. Workspace and crate layout

- A single Cargo workspace, Rust **edition 2024**, one crate per the canon crate map, `dir == crate name`. See [./ARCHITECTURE.md](./ARCHITECTURE.md) for the full DAG and responsibilities.
- The dependency DAG is **acyclic, rooted at `base`**. Direction is enforced three ways: (1) code review, (2) `cargo-deny` for license/advisory/duplicate-version bans, (3) an architecture test in CI that parses each crate's manifest and asserts no crate depends on a crate above it in the DAG. **TODO-VERIFY**: pick the mechanism for the layering test (`cargo-deny` does not check internal layering; candidates are a hand-rolled test over `cargo metadata`, or `cargo-modules` / a `cargo-arch`-style lint).
- **`app` is the only crate that may depend on `hyperliquid`.** `engine` and `sim` program against `venue` traits exclusively. A direct `hyperliquid` dependency anywhere else is a CI failure.
- `strategy` has **no** dependency on `venue`, `oms`, or `risk`. Strategies cannot reach the wire by construction (ADR-0002). Enforced by the layering test.
- No crate re-exports another crate's types under a new name to dodge the DAG. The vocabulary is `base`'s and only `base`'s.

### Module layout within a crate

- `lib.rs` (or `main.rs` in `app`) is a table of contents: `mod` declarations, the crate's public re-exports, crate-level docs. No logic.
- One concept per module; file name is the concept (`book.rs`, `microprice.rs`, `ofi.rs`, `allocator.rs`). Avoid `utils.rs`/`helpers.rs`/`common.rs` — name the actual responsibility.
- **Facade grouping.** When a crate's flat leaf list sprawls, group related leaves under a subdirectory whose `mod.rs` is a _pure facade_ — it declares the leaves and re-exports them (`mod scalar; pub use scalar::*;`), holding no types itself. `lib.rs` re-exports the groups so the crate's public vocabulary stays **flat** (`base::Pxx`, never `base::pxx::Pxx`); downstream crates import flat, so an internal regroup ripples to no other crate. Group by responsibility (`base`: `pxx`/`qty`/`instrument`/`time`/`book`/`ident`/`fixed`; `record`: `records`/`journal`/`control`; `signal`: `signals`/`stats`), keeping the tree balanced — group when a flat list stops reading well, but one level of grouping is almost always enough (not too wide, not too deep).
  - **Internal cross-references stay `pub(crate)`.** A leaf used across the crate but not part of its public API is re-exported `pub(crate)` from its group facade (`fixed`'s `SCALE`, `hyperliquid`'s `wire_decimal`); only genuinely public items get a `pub` re-export at `lib.rs`. A glob facade (`pub use leaf::*`) propagates each item at its own visibility, so the two mix in one line.
  - **Never name a leaf the same as its group** — clippy's `module_inception` rejects `ring/ring.rs`. Name the leaf for its role: `ring/spsc.rs`, `replay/harness.rs`, `allocator/fold.rs`, `instrument/spec.rs`.
  - **Tests mirror this tree** in `src/tests/` (§6): one test file per group/module, nested `mod`s for leaves.
- Public surface is deliberate: `pub` only what another crate needs; `pub(crate)` for cross-module internals; everything else private. The narrower the surface, the cheaper the refactor.
- Hot-path code and control-plane code do not share a module. The async/sync boundary is a module boundary so it is impossible to accidentally `.await` next to spin-loop code.

---

## 1. Newtype discipline

No bare primitive crosses a public boundary if it carries a unit, an identity, or an invariant. This is the single most load-bearing convention; it is how venue rounding rules and the `$10` min-notional become unrepresentable-when-wrong rather than asserted-at-runtime.

### Money and sizes are fixed-point newtypes, never `f64` on the order path

```rust
// SKETCH — base. Shapes only; field/repr detail not binding.
pub struct Pxx(/* fixed-point, tick-aware */);
pub struct Qty(/* fixed-point, lot-aware */);
pub struct Notional(/* fixed-point */);

pub struct AssetId(u32); // = position in HL meta universe; the order-wire `a` field
pub struct Cloid(u128);  // client order id, 128-bit
pub struct Oid(u64);     // venue order id
pub enum Side { Bid, Ask }
pub struct SignedQty(/* Qty + Side, or a signed fixed-point */); // inventory / target exposure
```

Rules:

- **`Pxx`, `Qty`, `Notional` are fixed-point integer-backed newtypes.** Never `f64` for a price or a size that touches an intent, a target book, an `OrderPlan`, the OMS, the recorder, or the wire. Binary floating point cannot represent decimal ticks exactly; accumulating fills in `f64` drifts. Use an integer mantissa scaled per instrument. **TODO-VERIFY**: choose the backing representation — fixed scale `i64` mantissa vs a decimal crate (`rust_decimal`) vs a hand-rolled `i128` scaled type — benchmarked against the hot-loop alloc/branch budget. Whatever is chosen, arithmetic is checked or saturating, never silently wrapping.
- **Float is permitted only inside signal/strategy math** (`signal` feature computation, AS/GLFT reservation-price arithmetic). The moment a value leaves a strategy as part of a `QuoteIntent`, it is converted to a tick/lot-valid newtype. Conversion is the _only_ place rounding happens, and it is a fallible, explicit call — see below.
- **`AssetId`, `Cloid`, `Oid` are distinct newtypes** and are not interchangeable, not `usize`, not raw `u*` at call sites. The OMS keys believed resting state by `Cloid`/`Oid`; mixing them is a class of bug we delete at compile time.
- `Side` is an enum, never a `bool` or a sign-carrying integer at API boundaries. `SignedQty` carries direction for inventory and `target_inventory`.

### Rounding lives in the constructor, exactly once

Tick/lot/precision rounding and the min-notional floor are enforced where a newtype is built from raw math, and nowhere else. HL price rounding is: **≤5 significant figures AND ≤ `MAX_DECIMALS − szDecimals` decimal places, with `MAX_DECIMALS = 6` for perps**; min order notional is **`$10`**. (See [./HYPERLIQUID.md](./venue/HYPERLIQUID.md) for the authoritative statement and **TODO-VERIFY** of edge cases.)

The instrument is the factory for its own valid prices/sizes: it owns the tick rules, so it mints `Pxx`/`Qty` and the rounding terminal reads at the call site. This keeps `(instrument, rounding)` encapsulated rather than threaded as positional args.

```rust
// fallible, rounded construction via the Instrument factory builder.
let bid = inst.price(raw).passive(Side::Bid)?;   // bid→down, ask→up — never round through the spread
let px  = inst.price(raw).nearest()?;            // also: .down() / .up() / .rounding(mode)
let sz  = inst.qty(raw).down()?;                 // never over-size
// enforces ≤5 sig figs AND ≤ (MAX_DECIMALS − szDecimals) decimals (Pxx), szDecimals (Qty).
// Notional floor checked at intent → target-book conversion, not deep in the wire layer.
```

- Rounding **direction is explicit** at the call site — `.passive(side)` for maker quotes so we never round a bid up through the spread; `.nearest()`/`.down()`/`.up()`/`.rounding(mode)` otherwise. No implicit nearest-even hidden in an arithmetic op.
- The wire layer in `hyperliquid` does **not** re-round; it serializes already-valid newtypes, applying only string formatting (trailing-zero stripping). Rounding twice in two places is how live and sim diverge.
- Serialized form for the wire (string `px`/`sz` with trailing zeros stripped, lowercase hex addresses, msgpack field ordering) is owned solely by `hyperliquid`; see §9 and [./HYPERLIQUID.md](./venue/HYPERLIQUID.md).

---

## 2. Error handling

- **Library crates (`base` … `sim`) return typed errors**, `thiserror`-style, one error enum per crate (or per subsystem within a crate). No `anyhow` in a library. No stringly-typed errors crossing a crate boundary.
- **`anyhow` is permitted only in the top-level binary crates (`app`, `research`)** — the composition root / offline tooling — for startup, config loading, file/CLI wiring where a human reads the context chain. It never appears in a library signature. (`research` is offline and never on the latency path, so its file-I/O fns use `anyhow::Result` directly.)
- **No `unwrap`, `expect`, `panic!`, `unreachable!`, indexing-that-can-panic, or `todo!` on the hot path or on any path that touches venue input.** This is a hard rule, lint-enforced (§7). The engine spin loop and every WS/REST parse path must be panic-free.
  - Malformed, unknown, or out-of-range venue data is handled **defensively**: log + drop the event, or transition `risk` to widen/halt, never `panic`. A single bad book frame must not kill the engine.
  - The hot loop returns/propagates typed errors or applies a defined fallback (widen, skip tick, veto). It never aborts the process from inside the spin.
- `expect` is tolerable **only** at process startup in `app` for genuinely unrecoverable invariants (e.g., "core pinning requested but no isolated core available") where failing fast before quoting is correct — and even there, prefer a typed error with a clear message.
- Result types are not swallowed: `#[must_use]` on constructors/builders that can fail; `let _ =` on a `Result` is a reviewable event, never reflexive.
- Panics that _do_ somehow occur are caught at task boundaries by the control-plane supervisor (§5), which restarts the task and arms/holds the `scheduleCancel` dead-man's switch (see [./RUNTIME.md](./RUNTIME.md)). A panic is a bug to fix, not a control-flow mechanism.

---

## 3. Hot-path discipline (allocation / locking / syscall free)

The engine spin loop — `book → signal → strategy → allocator → risk → oms diff → plan` — is **allocation-free, lock-free, and syscall-free in steady state**. This is the jitter budget's whole point (canon `jitterBudget`: hot-loop p50 low-single-digit µs, p99 < ~50µs, p999 < ~200µs on the target box, EXCLUDING venue RTT). These are headroom/regression targets, not tick-to-trade claims.

### Allocation

- **Pre-size everything at startup.** Ring buffers (`disruptor`/`rtrb`) allocate capacity once at construction; book ladders, signal accumulators, the reused `IntentBuf`, the target-book buffer, and the `OrderPlan` buffer are owned and reused across ticks.
- `smallvec` for small bounded inline collections (e.g., a per-instrument quote ladder of known max depth). `bumpalo` arena for per-tick transients that are **bulk-reset once per cycle** — allocate freely within a tick, reset the arena at tick end, never per-object free in-loop.
- **No global-allocator hits inside the loop.** No `Vec::new`/`push`-growth, no `String`, no `Box`, no `HashMap` insert-grow, no `format!`, no `to_string`, no `clone` of an owned heap structure on the hot path. Parse-in-place and reuse owned buffers.
- The control plane _may_ allocate (it is I/O-bound and tokio-scheduled); a custom global allocator (`jemalloc`/`mimalloc`) for the control plane is permitted if profiled-justified, but **the hot loop must not reach the allocator at all** regardless. **TODO-VERIFY**: whether to install a non-default global allocator process-wide, given the hot loop should never hit it.

### Locking

- **No `Mutex`, `RwLock`, or any blocking lock on the hot path.** The async↔sync boundary is _exactly_ the two SPSC rings (ingress / egress); nothing else crosses.
- Cross-thread shared cursors/atomics are wrapped in **`crossbeam_utils::CachePadded`** (the standalone `cache-padded` crate is deprecated; do not use it). Padding is 128B on x86-64/aarch64 to cover adjacent-line prefetch. Lay out hot structs so producer-written and consumer-written fields sit on **separate cache lines**.
- Atomics on the hot path use the weakest correct ordering, documented at the use site (why `Acquire`/`Release`/`Relaxed` is sufficient). No `SeqCst`-by-default.

### Syscalls and time

- **No syscall inside the loop**: no `println!`/`eprintln!`, no file I/O, no `SystemTime::now()`, no network, and no uncalibrated wall-clock read on the hot path — hot-path time comes only from the TSC-backed `Clock` (next bullet). (`Instant::now()` is vDSO, not a real syscall, on Linux; we still route hot-path time through `Clock` for determinism and parity.)
- Time on the hot path is read via the **injectable `Clock` trait** backed by the TSC (`quanta` cross-platform default; `minstant` only if Linux-x86 and profiled-justified). TSC reads are valid _only because_ engine threads are core-pinned (raw `rdtsc` is per-core). See [./RUNTIME.md](./RUNTIME.md).
- **Wall-clock (unix ms) is used only at the edges** — nonces, `expiresAfter`, `scheduleCancel` times, recorded timestamps — never inside a decision.

```rust
// base. Injectable so sim drives a virtual clock and tests mock it.
pub trait Clock {
    fn now(&self) -> MonoInstant; // TSC-backed in prod; no syscall in-loop
}
pub trait WallClock { // edge-only
    fn now_unix_ms(&self) -> WallMs; // nonces, expiresAfter, scheduleCancel, recording
}
```

### Async/threading rules

- The engine runs on a **self-pinned `std::thread`** (set affinity + RT priority first thing in the closure via `core_affinity` / `thread-priority`). **Never** `spawn_blocking` or `block_in_place` for the engine — those are an unpinned, capped pool for short blocking bursts, the wrong tool for a persistent spinner.
- **No `.await`, no async primitive, no blocking call inside the spin loop.** Wakeups touch `tokio::sync::mpsc` / `Notify` only at the ring edge in the control plane.
- Within the control plane: `crossbeam-channel` for sync-only fan-in, `tokio::sync::mpsc` for the async edge, `flume` where a single channel must be both awaited and received synchronously. These never appear on the hot path.

### Enforcement

- The jitter budget is a **measured regression gate** in CI/bench on the target box, not a code comment. Hot-loop entry/exit are TSC-timestamped; the bench asserts p99/p999 against the budget and fails the build on regression. Concrete numbers are measured per box (consumer metal now, ap-northeast-1 later) and recalibrated.
- Allocation-freedom of the hot loop is asserted in a test using an **allocation-counting global allocator under `#[cfg(test)]`** (or `dhat`) that wraps a representative `book→…→plan` cycle and asserts **zero** allocations after warmup. This is a first-class test, not a manual audit.
- A `#![deny]` of the relevant clippy lints (§7) on hot-path modules (e.g. via module-level `#![warn]`/`#![deny]` attributes or a clippy config scoped to those crates) catches `unwrap`/alloc-prone idioms at lint time. **TODO-VERIFY**: exact clippy lint set + whether per-module scoping or a workspace `clippy.toml` with `disallowed-methods` is the cleaner enforcement.

---

## 4. Determinism and parity

Determinism is a correctness property, not a nicety (ADR-0003, canon `crossCuttingPrinciples`): **same inputs → same intents**, live == sim == research.

- No wall-clock, no `HashMap` iteration order, no thread-timing, no RNG-without-seeded-injectable-source inside a decision. Iterate ordered collections (`BTreeMap`) or sort explicitly where order matters for output.
- All nondeterminism is injected behind a trait so sim/tests substitute it: `Clock` (virtual clock in sim), any randomness (seeded), any external feed (recorded in sim).
- **Signal definitions are the parity contract.** A feature computed in `signal` (Rust) must equal the feature computed in Python/Polars on the recorded data. Where a signal is Rust-only on the hot path, Python **reads its recorded output** rather than reimplementing it — never two implementations of one signal. See [./SIGNALS.md](./SIGNALS.md) and [./RESEARCH.md](./RESEARCH.md).
- Strategies are **pure functions** of `(Snapshot, InventoryView, Params)` wherever possible (ADR-0002), so research and sim reproduce live decisions. Hidden mutable state in a strategy that is not part of its declared params is a parity bug.
- The recorded on-disk format (`record`) carries **monotonic + wall + venue timestamps** on every event so sim/research reconstruct ordering deterministically. The format is versioned and self-describing; see [./RECORDING.md](./RESEARCH.md).

---

## 5. Logging and metrics

Observability lives on the **control plane and a dedicated low-priority drain**, never in the spin loop. The [`vitals`](../crates/vitals) crate is the implementation; [./OBSERVABILITY.md](./OBSERVABILITY.md) is the full contract.

- **Structured logging** via `tracing` (spans + structured fields, never `format!`-ed prose). Library crates emit `tracing` events; `app` installs the subscriber (`vitals::init`). Output goes to **stderr** (so stdout stays clean for data output); JSON in production for ingestion, pretty on a dev TTY.
- **The hot path does not log directly.** It records what it needs into reused buffers / counters; the recorder and a low-priority telemetry drain off the control plane emit it. No `tracing` macro, no allocation, no I/O inside the spin loop (§3). This is why recording "never perturbs the hot path."
- **Metrics** via `metrics` (the `metrics-rs` facade), exported over a **Prometheus scrape endpoint** on the control plane today; an `otlp` seam (`vitals` feature) is reserved for AWS (AMP/Tempo) later. Emitting crates call the **typed helpers in `vitals::metrics`** (the single source of truth for names/labels), never the facade macros with a raw string — this bounds cardinality and prevents name drift. Hot-loop samples (per-iteration latency from clock deltas, ring depth/backpressure, batch sizes) are pushed lock-free in-loop onto an SPSC ring and folded into HDR histograms off-loop (RUNTIME §10).
- **Mandatory instrumented surfaces**: per-iteration hot-loop latency (p50/p99/p999), ingress/egress ring occupancy and any overflow/backpressure event, WS connect/disconnect/reconnect, `scheduleCancel` refreshes and fires, rate-limit budget consumed (IP weight, per-address), OMS reconcile deltas (believed vs venue), risk veto/clamp/scale counts, kill-switch state transitions. The catalog and per-phase emit status live in [./OBSERVABILITY.md](./OBSERVABILITY.md); see also [./RUNTIME.md](./RUNTIME.md) and [./RISK.md](./RISK.md).
- Log levels: `error` = action required / invariant broken; `warn` = degraded but handled (reconnect, defensive widen, clamp); `info` = lifecycle (startup, subscribe, shutdown); `debug`/`trace` = dev only, compiled-out or filtered in prod. No `info`-spam per market event.
- **Never log secrets**: agent-wallet private keys, signing material, API credentials. These are loaded by `app` from the environment/secret store and never enter a log line or an error message. See §9.

---

## 6. Testing strategy

Layered, with parity as the apex. Each layer is a CI gate.

1. **Unit tests** — every signal and every strategy as a **pure function**. Given a fixed `Snapshot` / `InventoryView` / `Params`, assert exact intents/features. The Allocator is unit-tested as a first-class component: opposing intents net (consistent with HL STP "expire maker"), same-side levels dedupe/aggregate, conflicts resolve per the documented priority policy, output respects tick/lot and `$10` min-notional. Newtype rounding/min-notional constructors are unit-tested at boundaries (just-below/just-above a tick, sub-`$10` notional, max-sig-fig edge).
2. **Property tests** — `proptest`/`quickcheck` for invariants that must hold over all inputs: newtype round-trip and rounding monotonicity; book reconstruction invariants (bids strictly below asks, no crossed book after applying any snapshot+diff sequence); OMS diff produces a plan that, applied to believed state, yields exactly the target book; Allocator composition is order-independent where the policy claims it is. **TODO-VERIFY**: settle on `proptest` vs `quickcheck` (lean `proptest` for shrinking + the `proptest-derive` ergonomics).
3. **Golden / snapshot tests** — for serialization that is signature-critical: msgpack action bytes, EIP-712 signing payloads, JSON we emit, the recorded on-disk format. Use `insta` (or committed golden fixtures). A change to a golden file is a deliberate, reviewed event because the bytes are what the venue verifies. See [./HYPERLIQUID.md](./venue/HYPERLIQUID.md).
4. **Replay / parity tests (apex, first-class CI artifact)** — `sim` replays a recorded session through the **same** `signal` / `strategy` / `risk` / `oms` code paths used live, with a virtual `Clock`, and asserts that signals and intents match the live-recorded ones bit-for-bit (within a documented tolerance for float-derived features). This is the guarantee that a Python-researched signal behaves identically in live Rust (ADR-0003). It runs in CI on a committed reference session. See [./RESEARCH.md](./RESEARCH.md) and [./SIMULATION.md](./RESEARCH.md).
5. **Jitter / allocation regression** — §3: the allocation-count test (zero allocs in the hot cycle) and the latency-budget bench gate. Latency numbers are box-specific and recalibrated; the gate catches _regressions_, not absolute marketing figures.

Conventions for tests themselves:

- **Tests live in a standalone `src/tests/` tree that mirrors the module layout**, not inline at the tail of each source file: one file per source module/group (`src/tests/pxx.rs` ↔ `src/pxx/`), nested `mod`s for grouped leaves, wired in with `#[cfg(test)] mod tests;` in `lib.rs`. Test bodies reach the crate's `pub`/`pub(crate)` surface only; a test that must exercise a module's **leaf-private** internals stays inline in that module as a documented exception (`// kept inline: exercises private …`) — never widen an item's visibility just to relocate its test.
- Tests are deterministic — seeded RNG, virtual clock, no wall-clock assertions, no sleeps-as-synchronization. A flaky test is a bug filed and fixed, not retried.
- `unwrap`/`expect` are fine **in test code** (not production code) where a failure is the test failing.
- Fixtures (recorded reference sessions, golden byte files) are versioned with the format version they target; see [./RECORDING.md](./RESEARCH.md).

---

## 7. Formatting, lint, CI

- **`cargo fmt`** is mandatory; CI runs `cargo fmt --check`. A single committed `rustfmt.toml` governs the workspace. No hand-formatting that fmt would change.
- **`cargo clippy` clean with `-D warnings`** in CI. Beyond default clippy:
  - Workspace-level **`#![deny(unsafe_code)]`** by default; any crate that needs `unsafe` (likely `engine` for pinning/atomics, `hyperliquid` for SIMD parse) opts in locally with `#![allow(unsafe_code)]` at the crate root and **every `unsafe` block carries a `// SAFETY:` comment** justifying it. Unsafe is contained, reviewed, and minimal.
  - **`disallowed-methods` / `disallowed-types`** via `clippy.toml` to ban hot-path footguns: `unwrap`, `expect` (outside tests), `panic!`, `f64`-typed money at API boundaries, `std::collections::HashMap` where iteration order leaks into output, allocation-prone calls in hot modules. **TODO-VERIFY**: finalize the exact `clippy.toml` list and which crates/modules it scopes to (workspace-wide vs hot-path-only).
  - Deny: `clippy::unwrap_used`, `clippy::expect_used` (production), `clippy::panic`, `clippy::float_arithmetic` scoped to order-path modules (allowed in signal math), `clippy::indexing_slicing` on hot-path modules.
- CI pipeline gates, all required to merge: `fmt --check` → `clippy -D warnings` → `cargo test` (unit + property + golden) → parity replay → architecture/layering test → `cargo-deny` → allocation + jitter regression bench. **TODO-VERIFY**: which gates run on every PR vs nightly (the jitter bench needs the target box and may be nightly/manual rather than per-PR).
- **`cargo-deny`** bans disallowed licenses, flags security advisories, and forbids duplicate/yanked dependency versions. Dependency additions are reviewed; the hot-path crate set keeps its dependency surface minimal (canon `crateMap` discipline).
- MSRV is edition-2024-current stable; pin the toolchain with `rust-toolchain.toml` so CI and dev agree. **TODO-VERIFY**: exact pinned toolchain version.
- Every public item carries a doc comment; `cargo doc` builds clean (deny `rustdoc::broken_intra_doc_links`).

---

## 8. Feature flags and configuration

### Cargo features

- Features gate **environment and capability**, not business logic. The same binary runs on a tuned prod box and a dev laptop via configuration, not via cfg-divergent strategy code.
- Canonical feature axes (names indicative, **SKETCH**):
  - `pin` / `no-pin` (or a runtime config flag): core-pinning + busy-spin wait strategy in prod; unpinned + `Sleep`/park wait strategy on a dev laptop without `isolcpus`/`nohz_full`. ADR-0001 mandates the _same binary_ runs both ways behind a flag.
  - `tsc-minstant` to swap the `Clock` TSC backend to `minstant` on Linux-x86 when profiled-justified; default `quanta`.
  - Optional third-party / self-run-node feeds (e.g. queue-position / L4-style data) behind a feature, since L4 is not in the first-party HL API (see [./HYPERLIQUID.md](./venue/HYPERLIQUID.md)).
- **No feature may change a signal or strategy output.** Features change _how_ we run (pinning, clock backend, feed source), never _what we decide_ — otherwise parity (§4) breaks. A feature that forks decision logic is forbidden.
- Default features are the dev-laptop-safe set so `cargo build`/`cargo test` work with no kernel tuning.

### Runtime configuration

- **The market universe and per-instrument params are config-driven and validated against the HL `meta` universe at startup** (ADR-0005). No hard-coded instruments. Config supplies the curated list (BTC, ETH, SOL + curated liquid alts); startup validation confirms `szDecimals`, tick/lot, `MAX_DECIMALS=6` price rounding, `$10` min-notional, and the margin table against live `meta`, and **refuses to start** on mismatch.
- Per-instrument params (tick/lot/`szDecimals`, leverage, risk limits, strategy enablement, AS/GLFT `gamma`/`sigma`/`A`/`kappa`, carry weighting, prediction betas/horizons) are **keyed by `AssetId`**. See [./MARKET_MAKING.md](./strategy/MARKET_MAKING.md), [./CARRY.md](./strategy/FUNDING_CARRY.md), [./PREDICTION.md](./strategy/PREDICTION.md), [./RISK.md](./RISK.md).
- Config is **typed and validated on load** (`serde` into typed structs, then a validation pass), not read ad hoc with `get("key")`. Format: TODO-VERIFY (lean TOML for human-edited config; structured env/secret store for credentials). Invalid config fails fast at startup in `app` with a clear `anyhow` context chain — never a mid-session panic.
- **Strategy params are an input, not a constant.** They are loaded from config (calibrated in research), injected into strategies, and **recorded** alongside a session so a replay reproduces the exact decisions. Hard-coding a calibrated parameter is forbidden — it breaks both config-driven operation and parity.
- **Secrets** (agent-wallet keys, credentials) are loaded only by `app` from the environment / a secret store, never committed, never logged (§5), never placed in a config file checked into git. The agent wallet (not the funded master key) signs all actions; see [./HYPERLIQUID.md](./venue/HYPERLIQUID.md).
- Capital, rate-limit budget (IP weight 1200/min, per-address), and open-order caps are **shared across the universe** and allocated per instrument in config (ADR-0005); the Allocator and `oms` respect these budgets.

---

## 9. Wire correctness (cross-reference)

Hyperliquid action correctness is signature-critical and is **encoded once in `hyperliquid`**, never duplicated upstream (canon `crossCuttingPrinciples`: "correctness over cleverness on the wire"). The convention here is the boundary rule; the authoritative detail is [./HYPERLIQUID.md](./venue/HYPERLIQUID.md).

- msgpack field ordering, lowercase hex addresses, trailing-zero stripping on `px`/`sz` strings, strictly-increasing ms nonces (bump on collision, respect the 100-nonce window per agent), and the two EIP-712 schemes (L1 phantom-agent vs user-signed) live in `hyperliquid` and are covered by golden tests (§6.3).
- **Exact wire fields and EIP-712 types are verified against the live Python SDK before implementing each action** (`updateLeverage`, `createSubAccount`, `approveAgent`, order/cancel/`batchModify`/`cancelByCloid`, `scheduleCancel`). This is a hard precondition, tracked as TODO-VERIFY in [./HYPERLIQUID.md](./venue/HYPERLIQUID.md), not resolved here.
- Quote with **Alo** (post-only maker); requote via **`batchModify`** to conserve IP weight (`1 + floor(n/40)`); rely on **STP "expire maker"**; arm **`scheduleCancel`** as a continuously-refreshed dead-man's switch paired with a WS ping (~50s; 60s server idle timeout).
- JSON market-data parsing uses **`sonic-rs`** with borrowed/zero-copy (`#[serde(borrow)]` / `&str`) fields and partial/lazy parsing of large book frames — parse only the fields strategies need on the hot path. WS via **`tokio-tungstenite`** (switch to `fastwebsockets` only if framing CPU is profiled hot). **TODO-VERIFY**: `sonic-rs` vs `simd-json` on our actual message shapes and target arch (the "faster" claim is vendor-reported); confirm `rtrb` chunked-API method names before relying on zero-copy reads.

---

## 10. Style & taste

Applies to **every** Rust file in the repo. `cargo fmt` does not enforce most of these.

- **Blank lines go BETWEEN blocks, never INSIDE them.** A block is anything with a body (`fn`, `impl`, `trait`, `struct`, `enum`, `mod`).
  - **Inside a fn body: no blank lines.** Cuddle statements together, even across logical sections. Don't separate comment-labeled sections with blanks — if a fn needs visual sections, split it into multiple fns.
  - **Between fns in an `impl`/`trait`: one blank line.** `cargo fmt` does not add this. Bulk fix (run once per indent level): `perl -i -0pe 's/\n(    \})\n(    (?:pub(?:\([^)]+\))? )?(?:async |const |unsafe )*fn )/\n$1\n\n$2/g'`
  - **Between trait associated types/consts and the first `fn`: one blank line** (after the last associated item, not between successive `type`/`const`).
  - **Between module-level blocks: one blank line** (rustfmt usually handles this).
- **Glob imports over explicit lists:** `use crate::module::*;`, not `use crate::module::{Foo, Bar};`.
- **One-word variable names** where you can — it forces clear semantics, and underscores are ugly. Keep coupled variables the same character length for visual alignment / manifest function shape.
- **Fully-qualified library symbols** at call sites, unless it scatters across lines or gets messy.
- **Inline single-use bindings.** A variable used exactly once must be inlined unless the compiler forbids it.
- **Method chains over serial reassignment.** The cleanest fn is one chained statement.
- **Iterators over explicit `for`/`while`/`loop`.** Use chained iterators + short closures; explicit loops only for side effects, mutation, or `async`.
- **No needless type hints.** Let inference work; reach for turbofish when it fails, explicit hints only as last resort.
- **Use the `base` newtypes** (`Pxx`/`Qty`/`Notional`/`SignedQty`/`Side`) — never bare `f64`/integers for money, size, or direction on the order path (§1). Float lives only inside signal/strategy math.
- **`where` clauses for trait bounds**, never inline `<T: Bound>`.
- **No `pub` fields.** Expose data through shallow one-liner accessors returning `&T`/`&mut T` (or a `Copy` for small newtypes). Preserves encapsulation; makes refactoring internals painless.
- **Re-export from the parent module.** A `pub` symbol's parent `lib.rs`/`mod` re-exports it (`mod foo; pub use foo::*;`) unless it collides.
- **One file, one type.** Each `struct`/`enum`/`trait`/`union` lives in its own module named the snake_case of the type (`OrderPlan` → `order_plan.rs`), carrying its impls and trait impls (unit tests live in the crate's mirrored `src/tests/` tree, §6). A **private** helper type bound solely to one public type may co-locate with it — the wire-DTO `Raw`/`Limit`/`Cancel` and config-section pattern, meaningless apart from their parent; the lintable invariant is therefore **at most one externally-visible (`pub`/`pub(crate)`) type per file**, not one type total. A helper shared across files gets its own file. Non-type items (free fns, consts) sit with the type they serve, or — when shared — in a purpose-named helper file holding no type (e.g. `scale.rs`); keep those `pub(crate)`. `lib.rs`/`mod.rs` is a table of contents: one `mod` + one re-export per file. `scripts/one_type_per_file.py` audits this (advisory, warn-only — runs in CI, never gates).
- **Types are all you need.** Encode invariants and state in the type system — newtypes, enums, making illegal states unrepresentable — so the compiler enforces correctness and runtime guards shrink to the boundaries. The signature tells the whole story; reach for a new type before a comment or a defensive check. A value that has been validated should have a type that says so.
- **Code as prose.** A function reads top-to-bottom like a sentence: chained iterators and methods, expressions over statement-soup, names that carry the meaning. If a line needs a comment to explain _what_ it does, rename or restructure until it explains itself; reserve comments for _why_.

> Carryover: `base` currently uses `pub` newtype/DTO fields from the Phase-0 pass; retrofit to accessors as those modules are touched.

---

## 11. Trait seams

A **pluggable policy, decision, or dependency** is a trait with a default impl — **even when there is only one impl today**. The trait makes it hot-swappable, reduces it to its essence (the minimal interface), and parks a deferred/calibration choice behind an interface instead of a TODO. **Be judicious:** plain data (`Pxx`/`Qty`/`Notional`/`Level`/`Exec`/`TargetBook`/`QuoteIntent`/`Features`/`FeatureRow`) stays an accessor struct, and a set of similar-looking types with heterogeneous signatures and no polymorphic consumer is _not_ a seam (a trait there is abstraction without a caller). One trait per file (§10).

The current seams (trait → default impl → what varies):

| Trait                                                 | Crate    | Default impl                                                      | What varies behind it                                |
| ----------------------------------------------------- | -------- | ----------------------------------------------------------------- | ---------------------------------------------------- |
| `Clock` / `WallClock`                                 | base     | TSC (prod) · `ManualClock` · sim `VirtualClock`                   | time source                                          |
| `MarketDataSource` / `ExecutionSink` / `AccountState` | venue    | `hyperliquid` (live) · sim `JournalSource`                        | the venue                                            |
| `Strategy`                                            | strategy | `Micropricer` (placeholder); MM/CARRY/PREDICTION                  | the edge thesis                                      |
| `Allocator`                                           | strategy | `Portfolio`                                                       | composition operator                                 |
| `ConflictPolicy`                                      | strategy | `SumMerge`                                                        | same-level priority/weighting (ALLOCATOR §4.2, open) |
| `RiskCheck`                                           | risk     | `PriceBand`/`FatFinger`/`ReduceOnly`/`InventoryCap`/`MinNotional` | the pre-trade checks (compose more)                  |
| `CDF`                                                 | signal   | `Normal`                                                          | VPIN bulk-classification distribution (Student-t)    |
| `LevelWeights`                                        | signal   | `ExpDecay`                                                        | multi-level depth weighting                          |
| `VolEstimator`                                        | signal   | `EwmaVol`                                                         | σ estimator family (realized/range-based)            |
| `FillModel`                                           | sim      | `MakerFill` (conservative) · `ImmediateFill` (optimistic)         | fill model (queue/optimistic/L4)                     |
| `FeeModel`                                            | sim      | `Fees`                                                            | fee schedule (flat/tiered)                           |
| `LatencyModel`                                        | sim      | `Latency`                                                         | latency model (constant/sampled distribution)        |

Deliberately **concrete** (one canonical behavior or pure data — not a policy):

- The `base` vocabulary (the newtypes/DTOs above) — data, exposed through accessors.
- `book::Book` — the single correct L2 reconstruction (tie-breaks pinned, RESEARCH §2); not a policy.
- The `signal` accumulators (`CVD`/`Ofi`/`MultiOfi`/`Vpin`/`Sigma`/`Fair`/`DepthImbalance`/`Funding`/`Substrate`) — each a single concrete _algorithm_ (no unifying accumulator trait; evaluated and rejected, SIGNALS §10), but **generic over** its internal policy seam, not collapsing it: `MultiOfi<W>`, `Vpin<C>`, `Sigma<E>`, `DepthImbalance<W>`, and `Substrate<W, C, E>` (default type params = the calibrated defaults). The algorithm is concrete; the policy stays least-presumptive (see below).
- `oms::Oms` — the single diff algorithm; tolerances are data.
- `record` (journal reader/writer/format) — the single on-disk codec; the rkyv-vs-bincode codec choice is a deferred TODO-VERIFY that would become a seam if it changes.
- `engine::Engine` — concrete orchestration (the runtime thread/ring wiring). `engine::Pipeline<S, A = Portfolio, W, C, E>` and `sim::Replay<W, C, E>` are themselves **generic over** their seams (Pipeline over the `Allocator` _and_ the signal families `W`/`C`/`E`; Replay over the families) with default type params, so live/replay stay swappable while default call sites are unchanged.

### Least Presumptive Impl (consumer side)

The seam table answers _should this be a trait?_ This rule answers the next question: _given a seam, does the consumer stay generic over it?_ **It must.** Wherever a type can be generic over a trait it depends on, it **is** — carrying a type parameter, never naming the concrete impl in its own type. Genericity ends only at a declared **composition root**, where the concrete is finally chosen. A seam defined but collapsed one layer up (a leaf `Vpin<C>` held as a hard-coded `Vpin<Normal>`) is the bug this rule deletes.

- **Static generics + a default type param**, not `Box<dyn>`. `Foo<P: Trait = Default>` is zero-cost, inlines on the hot path, and leaves every default call site (`Foo`, `Foo::new`) byte-for-byte unchanged. Reserve `dyn` for genuinely _heterogeneous runtime_ composition — a `Vec<Box<dyn RiskCheck>>` folded in order, not a single swappable policy.
- **Two constructors per consumer:** a generic injector (`with_policies` / `with_allocator` / `with_substrate`) over `T: Trait`, and a concrete-default constructor (`new` / `Default`) on the defaulted type that builds the canonical impl. Established by `Sigma::new`/`Sigma::ewma`, `Portfolio::new`/`Default`, `Substrate::with_policies`/`new`.
- **Prototype-and-clone** when a generic consumer mints many `T: Trait` instances whose params are uniform (a bare bound has no constructor): hold one `T` prototype and clone it — `Substrate` clones its `W`/`C`/`[E; 3]` into each instrument's bundle.
- **Composition roots** (where concretes are picked, and genericity legitimately ends): `app` (the venue — selects `hyperliquid`); a consumer's concrete-default constructor (`Substrate::new`, `Pipeline::new`); test/bench harnesses. A root _chooses_ an impl; it does not _bake one into a struct's type_ — the generic seam is still there for the next caller.

---

## 12. Documentation & diagrams

Docs are part of the codebase, held to the same bar; the spec leads the code, and when they drift the doc is fixed.

- **Terse markdown.** Short declarative sentences, lists over paragraphs, one idea per line. Cut hedging and restatement; if a section can be a table or three bullets, make it one. Trim verbose prose as you touch it.
- **Bias toward diagrams.** When explaining structure, data flow, or a state machine, reach for a **mermaid** diagram before a paragraph — it usually carries the idea better. The visual map is [./DIAGRAMS.md](./DIAGRAMS.md); follow its visual language (§0: colour = crate, shape = role, border = lifecycle) so new diagrams stay consistent, and add the diagram there (or alongside the spec it explains).
- **Diagrams must render.** Valid syntax, labels with special characters quoted. Verify before committing with the mermaid CLI (no install): `npx -p @mermaid-js/mermaid-cli mmdc -i docs/<doc>.md -o /tmp/<doc>.svg` — each ` ```mermaid ` block becomes `<doc>-N.svg`, and a syntax error prints ❌ with the cause. A broken diagram is worse than none.
- **Doc comments.** Every public item carries one; `cargo doc` builds clean with `rustdoc::broken_intra_doc_links` denied (§7).

---

## Open questions

Deliberately deferred; resolve before or during implementation. External facts marked **TODO-VERIFY** are unconfirmed against the live venue / a fresh benchmark.

- **Fixed-point backing for `Pxx`/`Qty`/`Notional`** — scaled `i64`/`i128` mantissa vs `rust_decimal`, benchmarked against the hot-loop budget (§1). Decides the entire money representation.
- **Hot-path queue choice** — `disruptor` (lowest latency + batch + integrated pinning, burns a core) vs `rtrb` (minimal wait-free SPSC) — run a micro-benchmark on the target box with real message sizes/core layout before locking in. **TODO-VERIFY**: no neutral 2026 head-to-head benchmark located; `rtrb` chunked/zero-copy API method names unverified.
- **Global allocator** — whether to install `jemalloc`/`mimalloc` process-wide for the control plane, given the hot loop must never hit the allocator regardless (§3). **TODO-VERIFY**.
- **Clock backend default** — `quanta` (cross-platform) vs `minstant` (Linux-x86, ~10ns vs ~31ns) behind the `tsc-minstant` feature; decide once we know the prod arch in ap-northeast-1. **TODO-VERIFY** the per-call latencies on the target box.
- **Layering/architecture-test mechanism** — hand-rolled `cargo metadata` test vs a `cargo-modules`/lint approach (§0). **TODO-VERIFY**.
- **Clippy enforcement scope** — final `clippy.toml` `disallowed-methods`/`disallowed-types` list and whether it is workspace-wide or hot-path-scoped (§3, §7). **TODO-VERIFY**.
- **Property-test framework** — `proptest` vs `quickcheck` (§6.2). Leaning `proptest`.
- **CI gate scheduling** — which gates run per-PR vs nightly, given the jitter/allocation bench needs the target box (§7). **TODO-VERIFY**.
- **Pinned toolchain version** for `rust-toolchain.toml` (§7). **TODO-VERIFY**.
- **Config format** — TOML for human-edited config; secret-store mechanism for credentials (§8). **TODO-VERIFY**.
- **WS/JSON stack** — `tokio-tungstenite` vs `fastwebsockets`; `sonic-rs` vs `simd-json` on our message shapes and target arch (§9). **TODO-VERIFY** (vendor-reported claims, maintainer comments — benchmark ourselves).
- **HL wire specifics** — exact fields/EIP-712 types for each action, base maker-fee sign, margin-tier tables, `MAX_DECIMALS` perp edge cases — all **TODO-VERIFY** against the live Python SDK; owned by [./HYPERLIQUID.md](./venue/HYPERLIQUID.md), not resolved here (ADR-0004).
