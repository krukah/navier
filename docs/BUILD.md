# Build backlog (autonomous loop)

Durable state for a self-paced `/loop`. The loop builds the **infra foundation** — up to,
but not across, the write-path / live / strategy-research boundary — so research and
strategy implementation can start on a sim-backed platform.

## Loop protocol (per iteration)

1. Read this file; pick the **first unchecked** task.
2. Read the cited spec doc first; build to it, in the owning crate (respect the DAG).
3. Keep every gate green: `just lint` (treefmt + House Lint, github:krukah/lint), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`, and the dep-direction test.
4. Commit locally (no push/PR), check the task off here in the same commit.
5. Conventions are binding: `docs/CONVENTIONS.md` (one type per file, no `f64` on the order path, terse docs, code-as-prose).

## Hard stop line — halt and summarize, do not guess

- The HL **write path** (msgpack/EIP-712 signing, nonces, action send) — signature-critical, TODO-VERIFY vs the live SDK, and it sends orders.
- Any **testnet/live order**.
- **Strategy calibration / research** (γ/σ/A/κ, betas, fill-model assumptions beyond a documented Phase-default).
- Any **consequential open decision** in the canon (e.g. fixed-point backing benchmark, allocator conflict policy). Make a documented provisional choice for _minor_ opens only; halt for the rest.
- Read-only live smokes (record/probe a few seconds) are fine; nothing that signs or sends.

## Backlog

### Observability foundation (landed) — OBSERVABILITY.md

- [x] `vitals` crate: one-call init (tracing→stderr JSON/pretty + Prometheus scrape endpoint), the typed metric-name catalog (single source of truth over the `metrics` facade), and the hot-path-safe `IterSample`→HDR drain. `otlp` feature reserves the AWS seam. — OBSERVABILITY.md, CONVENTIONS.md §5, RUNTIME.md §10
- [x] Wire control-plane instrumentation: `hyperliquid` reader ws/feed metrics + `tracing`; `app` init guard, live `/metrics`, and the `tape` loop demonstrating the §10 drain end-to-end. — OBSERVABILITY.md §2–4
- [x] Local IaC stack (`infra/`): docker-compose (Prometheus + Grafana + Loki + promtail), dashboards-as-code (jitter; Feed Connectivity), multi-stage cargo-chef Dockerfile, CI `infra` validation job. AWS Pulumi path sketched + deferred (`infra/aws`). — OBSERVABILITY.md §5–6
- [ ] (Phase 3+) Call the order-path metric helpers as those paths land: `scheduleCancel`, rate-limit weight, OMS reconcile deltas, risk veto/clamp/scale, kill-switch state. — OBSERVABILITY.md §3

### Close Phase 1 — capture correctness

- [x] Commit a small reference journal fixture; a test reconstructs its book + microprice and asserts invariants, and `research/navier_journal.py` reproduces the same values (parity gate, Gate 1 #3). — RESEARCH.md §1, SIGNALS.md §2
- [x] Forced-disconnect resync test: drop the stream mid-session, assert the book recovers cleanly from the next snapshot (Gate 1 #2). — HYPERLIQUID.md §9

### Phase 2 — sim & parity

- [x] `signal`: `Snapshot` + closed-form features (microprice anchor, best-level imbalance) over `book`. — SIGNALS.md §1–2
- [x] `signal`: best-level OFI (§4.1), signed CVD/trade-flow (§5.1), funding context (§7) — fully-pinned accumulators, folded over `base`/`book` types with windows/params injected. — SIGNALS.md §4–7
- [x] `sim`: in-memory `venue` (`MarketDataSource` replaying a journal) + virtual `Clock`. — RESEARCH.md §2
- [x] `sim`: fill model (maker fill when book trades through a resting level), fees (maker/taker), funding accrual on oracle px, latency. — RESEARCH.md §2
- [x] Replay-parity harness: replay a recorded session through the same `signal` paths, assert `Snapshot` equality (exact fixed-point / tolerance for floats); wire as a gate. — RESEARCH.md §4, CONVENTIONS.md §6
- [x] Journal → Parquet transcode (offline tool) + `research/` Polars load helpers. — RESEARCH.md §1.3–1.4

### Phase 3 — engine infra (sim-only; no signing/live)

- [x] `strategy`: `Strategy` trait, `QuoteIntent`, `IntentBuf`. — FRAMEWORK.md §1–3
- [x] `strategy`: `Allocator` — compose intents into one target book/instrument (net opposing, merge same-side, size under budget). — ALLOCATOR.md
- [x] `risk`: pre-trade gates on the composed target (per-level sanity + per-instrument inventory cap; clamp/scale/veto). Aggregate gross/net/leverage scaling (§3.2–3.3, needs equity/marks) + posture/kill state machine (§5–6) are follow-ups. — RISK.md
- [x] `oms`: diff the risk-approved target book into a minimal `OrderPlan` (place/cancel/batchModify) keyed by `Cloid`. (OrderState machine, rate-budget shedding, reconciliation §2/§5/§6 are follow-ups.) — OMS.md
- [x] `engine`: wire the full spin loop `book → signal → strategy → allocator → risk → oms → plan`, exercised through `sim`. — RUNTIME.md, ARCHITECTURE.md
- [x] Throwaway reference MM (microprice-centered quoter) to prove the loop emits `OrderPlan`s in sim end-to-end. Not calibrated — a placeholder for real strategy work. — MARKET_MAKING.md

### Phase 4 — signal completion (decisions made; SIGNALS §10 "Decided defaults")

Decisions resolved in SIGNALS §10 — now buildable. Numeric priors are dev/paper values (injected, calibrated later on recorded sessions); spec decisions are binding. The price-impact `β`/R² magnitude and exact per-asset `V` stay calibration (need recorded data), not blockers to building.

- [x] `signal`: multi-level imbalance `I^(L)` (closed-form, `ρ=0.5`/`L=5`); Python mirror + golden vector. — SIGNALS.md §3, §10
- [x] `signal`: multi-level OFI `OFI^(L)` — per-level (by index) Cont et al. multi-level OFI, reduces to best-level at L=1, `ρ=0.5`/`L=5` via `LevelWeights`; golden vector (Rust-only → recorded output, no Python reimpl). — SIGNALS.md §4.2–4.3, §10
- [x] `signal`: VPIN toxicity — equal-volume buckets, bulk classification behind a `CDF` seam (`Normal` default), `n`/`V` injected; golden vector. — SIGNALS.md §5.3, §10
- [x] `signal`: volatility σ — EWMA per `Quote`/`Risk`/`Carry` horizon (half-life 10s/60s/1800s priors), time-aware decay, behind a `VolEstimator` seam. — SIGNALS.md §6, §10
- [x] Expose `I^(L)`/`OFI^(L)`/`vpin`/`σ` on `Snapshot` (via `Features`) and fold them in the engine `Pipeline` — through a shared `signal::Substrate` (book + accumulators + materialize), the same code `sim` will replay through. — SIGNALS.md §1
- [x] Rewire `sim::Replay` onto `signal::Substrate` (drop its duplicate accumulator folding) and extend the replay-parity `FeatureRow` with `I^(L)`/`OFI^(L)`/`vpin`/`σ`. — RESEARCH.md §4

### Phase 5 — trait boundaries (refactor existing code to composable seams)

Draw clean, idiomatic trait seams where a concrete type is really a _policy/decision/dependency_ — to make it hot-swappable and reduce it to its essence ([[feedback-traits]], CONVENTIONS §10). **Judicious, not indiscriminate:** plain data (`Pxx`/`Qty`/`Level`/`Exec`/`TargetBook`/`QuoteIntent`/`FeatureRow`) stays accessor structs; only genuine seams get a trait. Each: trait + the existing concrete as the default impl, no behavior change, gates stay green.

- [x] `risk`: a composable `RiskCheck` trait — decompose `RiskGate::admit` into `PriceBand` / `FatFinger` / `ReduceOnly` / `InventoryCap` / `MinNotional` impls the gate folds over, so new checks (drawdown, leverage) compose without touching the gate. — RISK.md §2–3
- [x] `sim`: `FillModel` trait (the RESEARCH §3 sketch) — `MakerFill`'s FIFO-back queue becomes one impl; `ImmediateFill` (optimistic upper bound) is a drop-in; L4-aware models likewise. — RESEARCH.md §3
- [x] `sim`: `FeeModel` + `LatencyModel` traits — `Fees` (flat) and `Latency` (constant) are the default impls; tiered fees / sampled-distribution latency (§3.1) drop in behind the interfaces. — RESEARCH.md §3.1
- [x] `strategy`: `Allocator` is now a trait (the ALLOCATOR sketch); `Portfolio` is the default fold impl, and the §4.2 priority/weighting policy lives behind a `ConflictPolicy` seam (default `SumMerge`). — ALLOCATOR.md §4.2
- [x] `signal`: evaluated a shared `Reseed`/`Accumulator` trait over `CVD`/`Ofi`/… — **deliberately not introduced** (heterogeneous update/reseed signatures, no polymorphic consumer; trait-for-trait's-sake). Documented in SIGNALS §10; the policy seams inside (`CDF`/`LevelWeights`/`VolEstimator`) are where traits earn their keep. — SIGNALS.md §9.4, §10
- [x] Seam sweep: 15 trait seams confirmed across the workspace and the inventory + the "deliberately concrete" list recorded in CONVENTIONS §11 (Trait seams), now a binding design convention. — CONVENTIONS.md §11

### Stop

- [x] **HALT.** Phases 4 (signal completion) and 5 (trait boundaries) are done. The sim-backed platform runs the full `book → signal → strategy → allocator → risk → oms → plan` loop with the complete signal substrate, folded identically through live and replay via one `Substrate`, every pluggable policy behind a trait seam (CONVENTIONS §11), and a cross-language parity gate. **Awaiting human go-ahead:** the HL write path (signing/nonces/send — TODO-VERIFY vs live SDK), testnet/live orders, strategy calibration (γ/σ/A/κ, betas, VPIN `V`/`n`/`σ_ΔP`, the multi-level-OFI book-aware refinement), and the Deferred lead-lag/PREDICTION scope call.

### Deferred — scope/product decision (below the halt: the loop never reaches it)

- [ ] Cross-venue lead-lag feed (§8) + PREDICTION family: external WS ingestion (Binance/OKX/Coinbase) + `cross_venue/` recording + β_LL calibration. Build only when PREDICTION is greenlit. — SIGNALS.md §8

### Phase 6 — calibration & go-live (post-halt, human-directed)

Two independent tracks; they converge only at the first testnet order. Calibration needs no account (read-only mainnet feed); the account/keys gate only the write path.

- [x] Calibration tooling v1: `research/capture.sh` (kick-off-able read-only mainnet record) + `research/calibrate.py` (stdlib fit of the VPIN bucket `V` + vol/spread/volume stats, CI-tested). — RESEARCH.md, SIGNALS §10
- [x] Capture a real mainnet session and fit the priors → committed `config/calibration.toml` (per-asset VPIN buckets BTC/ETH/SOL + global priors). Surfaced that the flat $50k VPIN bucket was wrong by ~1000× for BTC — buckets must be **per-asset** (turnover spans ~50× across the universe).
- [x] Make `SubstrateConfig` per-asset (VPIN bucket keyed by `AssetId`, default fallback) + load `config/calibration.toml`. Per-asset config + `with_*` builders (signal); `app::calibration::Calibration` parses the TOML and resolves coin→`AssetId` through the session `Universe` (the file is keyed by symbol; SOL→meta index 5, not the archive's 2) into a `SubstrateConfig` — file authoritative, §10 `default()` the fallback, unknown coins skipped. `Pipeline::with_config` is the consumer hook (engine); `navier config <toml>` prints the resolved config against live meta. Loader unit-tested. The only remaining gap is a live `Pipeline` binary to _run_ it (past the write-path line).
- [x] Refit VPIN buckets on a week of bulk fills (not a 10-min slice): `research/reservoir_vpin.py` over Reservoir `hyperliquid/fills` via DuckDB-over-requester-pays-S3 (~8M fills, one-sided/double-count handled). → `calibration.toml` v4 (BTC $46.4M, was $88.2M — the 600s slice ran ~1.9× hot; ETH/SOL ~confirmed). Arithmetic CI-tested. — RESEARCH §1.5
- [x] Recorded Rust signal-output transcode (SIGNALS §9.3): `navier signals <journal> <csv>` folds a session through the shared `Substrate` (`sim::Replay`) → per-event `FeatureRow` CSV. `calibrate.py ofi_impact` regresses Δmid on OFI over non-overlapping windows → `β`/R²/n (§4.4). Tooling + a committed signals-CSV fixture + tests (synthetic OLS exactness, recorded-path smoke) are in CI. **The β estimate itself is not yet config-grade** — a 600s session gives only n≈59 windows (R² 0.01–0.22, drift-dominated); needs a longer / multi-session capture before it feeds the strategy (left out of `calibration.toml`).
- [x] Microprice `g(I,S)` (§2.3) — **calibration done; signal-impl deferred.** `research/microprice.py` validated the substrate's weighted-mid adjustment vs realized forward mid drift over the archive week (per imbalance bin, multi-horizon). Verdict: shape correct (corr ≈ 0.97) but spread-bounded → undershoots drift ~2.5–8.5×; data motivates the Stoikov microprice. Caveat recorded: target the short-horizon component, not 60s drift (else it double-counts OFI β). Arithmetic CI-tested.
- [ ] Microprice **signal-impl**: the Stoikov absorbing-Markov-chain estimator in `signal`, fed by recorded signal CSVs, replacing weighted-mid as the anchor (with the short-horizon caveat above). Net-new signal work, not just calibration; deferred.
- [x] Historical-archive ingestion (third data tier) for bulk calibration — RESEARCH §1.5. HL official `hyperliquid-archive` L2 (sub-second, OFI-capable): `hyperliquid::archive_book_event` (reuses live `normalize_book`) + `navier archive <dir> <csv>` (lz4 frame-decode → `sim::Replay` in `SnapshotFold::Update` → signal CSV). Fit OFI `β` on a week (~3.27M snapshots): R² 0.40/0.53/0.48, n≈57.5k/asset → `config/calibration.toml` v3, with the fold caveat. Reservoir fills (parquet, CVD/VPIN) + `fundingHistory` REST (carry) remain when those signals need bulk history. Parity gate stays self-recorded.
- [ ] **Live-path OFI fold alignment** — the archive β is from multi-level snapshot-diff OFI (`SnapshotFold::Update`); the live path folds OFI from BBO updates. A 1h live-fold cross-check shows the β _slopes_ agree within ~0.6%/15% (BTC/ETH) across folds — β transfers; the fold mainly affects R². So lower-risk than feared: confirm with a longer live-fold capture, then either fold is usable (recalibrate R² for the chosen one). Decide before β feeds a strategy.
- [ ] **Account / crypto (operator, no code; gates the write path):** wallet → testnet USDC faucet → `approveAgent` (agent wallet — trades, can't withdraw) → store agent key as a secret. Confirm steps against the live HL testnet. **Tooling landed (offline):** `navier faucet` (unsigned `claimDrip`), `navier agent [--agent-address]` (keystore-native approveAgent), and a `cast`-keystore Bridge2 deposit — all wired in the repo-root `justfile`; full runbook in [OPERATIONS.md](./OPERATIONS.md).

### Write path (human-directed; underway on `write/hyperliquid-write-path`) — WRITE_PATH.md

The `hyperliquid` write path, built offline against Python-SDK golden vectors. WP-0..WP-7 sign/send nothing real; WP-8 (first testnet action) stays halted behind the account/operator track above + explicit go-ahead. Plan, file layout, and the TODO-VERIFY checklist: [WRITE_PATH.md](./venue/WRITE_PATH.md).

- [x] WP-0: golden vectors from `hyperliquid-python-sdk` — `crates/hyperliquid/tests/golden/{generate_vectors.py,l1_vectors.json}` (10 vectors: dummy/order Gtc·Ioc·Alo/cancel/cancelByCloid/batchModify/scheduleCancel±time/vault; 3 cross-checked verbatim against the SDK's committed `signing_test.py`). — HYPERLIQUID §4
- [x] WP-1+2: signing core — `Network`/`Tif`/`OrderWire` + the `L1Action` catalog (order/cancel/cancelByCloid/batchModify/scheduleCancel), `action_hash` (rmp-serde `with_struct_map` msgpack ++ nonce_be8 ++ vault_byte ++ expires_after → keccak), phantom-agent EIP-712 (alloy `sol!`/`eip712_domain!`), and `AgentWallet::sign_l1` → `{r,s,v}`. All 10 golden vectors pass byte-for-byte (hash + mainnet/testnet sig) in `tests/signing_golden.rs`. — HYPERLIQUID §4.1, §6
- [x] WP-3: `Nonce` per-agent cursor — `next(WallMs)` = `max(now_ms, last+1)`, tracks wall when advancing, bumps on within-ms collision, never regresses on backward skew (wall read at the edge). Unit-tested. — HYPERLIQUID §4.4
- [x] WP-4: `translate(asset, &OrderPlan) → Vec<L1Action>` — Place→`order` (Alo), Cancel→`cancel`(a,o), CancelByCloid→`cancelByCloid`(asset,cloid-hex), BatchModify→`batchModify` keyed by cloid (the OMS is cloid-space). `wire_decimal` renders a `base` mantissa to the SDK `float_to_wire` string (proven the inverse of `Pxx::from_decimal_str`); `ModifyTarget` (oid|cloid, untagged) + a `batch_modify_cloid` golden vector prove the cloid-as-oid wire shape. Unit-tested. — HYPERLIQUID §5, §7
- [x] WP-5: `ExchangeRequest` (signed `/exchange` body — action+nonce+`{r,s,v}`+vault?/expires?, JSON-tested against the SDK order vector), `PostRequest` (WS `post` envelope), `Network` REST/WS URLs, and `Execution` impl `venue::ExecutionSink` — **sync** `submit` translates → reads the wall clock for the `Nonce` → signs (CPU) → `try_send`s onto a bounded channel (the one async↔sync seam; full = `VenueError::Transport` backpressure). Asset resolved from order-bearing actions + a `cloid→AssetId` index (no boundary change). Unit-tested (enqueue, cancel-only resolve, reject-on-unresolved, backpressure). — HYPERLIQUID §3.3, §5
- [x] WP-6: `DeadMansSwitch` arm/refresh policy — `refresh(now)` arms `scheduleCancel` `lead` ms out (clamped ≥5s future), skipping ticks inside the 5s spacing floor; `disarm(now)` removes it. Pure (wall clock at the edge); the produced action signs/enqueues through `Execution`. The ~50s WS ping already lives in the read path (`reader.rs`). Unit-tested (arm, spacing-skip, lead-clamp, disarm). — HYPERLIQUID §10
- [x] WP-7 (signing core): user-signed scheme — `MasterWallet` signs `approveAgent` via hand-rolled EIP-712 (domain `HyperliquidSignTransaction`/1/**421614**/0x0; the `HyperliquidTransaction:ApproveAgent` primary type's colon defeats `sol!`). `ApproveAgent` action + `signatureChainId:"0x66eee"`. 4 golden vectors (named/unnamed × mainnet/testnet) match the SDK's `sign_agent` byte-for-byte. **Corrected** the spec: chainId is 421614, not 42161. The `navier agent` CLI landed — a thin wrapper over `MasterWallet::approve_agent[_hex]` (dry-run unless `--submit`); with `--agent-address` it approves an _externally generated_ agent so the agent key never touches navier (keystore-native, OPERATIONS.md). — HYPERLIQUID §4.2
- [x] **Transport loop — `ActionSender`:** drains the egress channel → WS `post` (id-correlated via `post_frame`, recv-gated at ≤100 inflight) → reconnect with backoff; `submit_rest` is the REST `/exchange` fallback (auto-degrade is a follow-up). Pure framing/correlation unit-tested (mirrors the read-path `Reader`); the live socket + the exact `post` response shape are **live-verified at WP-8** (TODO-VERIFY the response payload). — HYPERLIQUID §3.3
- [ ] **HALT — WP-8 first testnet action.** Wire `app` to `Network::Testnet`, drain the egress channel over the transport loop, send a single tiny `Alo` order → cancel → batchModify → arm scheduleCancel. Needs the agent wallet (above) + explicit go-ahead.

### Live loop — close the runtime end-to-end (offline-buildable; on `write/approve-agent-cli`)

Everything between the decision pipeline and the venue, so the moment an account exists WP-8 is just "run". Each: build to the owning crate's spec, gates green, commit.

- [x] User-channel read path — `orderUpdates`/`userFills` → `OwnFill`/`OwnOrderUpdate` (parse + normalize + address-keyed subscribe). Live subscription wiring + response shapes verified at WP-8. — HYPERLIQUID §3.1–3.2
- [x] LL-1 OMS reconciliation (§6) — `Oms::on_fill` shrinks/drops the filled order's believed resting size from venue truth (`RestingOrder::fill`); the engine pipeline routes `OwnFill` → `oms.on_fill` alongside the inventory fold. Unit-tested (partial→shrink, full→drop, unknown cloid→ignored). (OwnOrderUpdate carries no status → status-removal needs a richer event; oid-discovery parked.) — OMS §6
- [x] LL-2 Reader live user-channel subscription — `Reader::with_user(addr)` adds the `orderUpdates`/`userFills` subscriptions to the session alongside the per-coin market subs (market-data-only without it). — HYPERLIQUID §9
- [x] LL-3a Risk posture machine (§5–6) — `Posture` (Normal/Widen/Halt/Kill), a pure severity-ordered value: `degraded`/`halted`/`killed` escalate (never downgrade), `connected` recovers all but a terminal Kill, `reset` clears it; `quoting`/`widening`/`cancelling` gate the loop. Unit-tested. — RISK §5–6
- [ ] LL-3b Aggregate gross/net/leverage scaling (§3.2–3.3) — a `RiskCheck` shrinking sizes to a binding exposure cap; needs account equity threaded through `RiskContext`. — RISK §3.2–3.3
- [x] LL-4 Engine egress ring + `Spinner` — `egress(cap)` SPSC ring (`EgressTx`/`EgressRx`, carries `OrderPlan`, mirrors ingress); `Spinner::tick(ingress, egress)` drains the ingress ring → folds the `Pipeline` at engine time → pushes each plan onto egress (the control-plane drain → `ExecutionSink` is LL-5). Ring round-trip + spinner drive unit-tested. — RUNTIME §1, §3
- [x] LL-5 Live `trade` composition (`app`) — `navier trade [testnet|mainnet]` wires the full hybrid runtime: `Reader.with_user` → ingress ring → `Spinner` (busy-spin thread) → egress ring → `Execution` (sign+enqueue) → `ActionSender` (WS post/REST). Runs the reference `Micropricer`; agent key + account from env; defaults to testnet. Compiles + composes; **running it is WP-8** (places real orders — needs the approved agent). Required `RiskGate` to hold `dyn RiskCheck + Send` (the engine runs on a dedicated thread). Follow-ups: the `scheduleCancel` dead-man's switch through one signing authority shared with `Execution`; the pinned/isolated thread (Sleep/park fallback for now); graceful shutdown.

### Live hardening — WP-8 crossed; running live on testnet (2026-06)

The bot quotes/fills/requotes live on HL testnet (operator-funded agent). Each item below was found and fixed by **running it against the real venue**, which static tests never exercised. All gated (fmt/clippy `-D warnings`/tests/`cargo deny`) and on `main`. The original top follow-up (inventory drift after reconnect) is now closed via the authoritative poll; the remaining open items are the mainnet-launch gate, not correctness holes.

- [x] **5-sig-fig price rounding** — the placeholder maker emitted raw microprice-derived px; `round_px` (directional: bid floors / ask ceils, never crosses) makes every order venue-valid. Was: every order rejected. — HYPERLIQUID §7.3
- [x] **Nonzero cloids** — `Oms::alloc_cloid` pre-increments (HL rejects a zero cloid), and the live trader **seeds the cloid cursor from the wall clock** so a session's cloids never collide with a prior run's. — OMS §3
- [x] **Reject → OMS reconcile (LL-6)** — venue post-rejections cross control-plane→engine on a dedicated **feedback ring** (`Cloid`); `ExchangeRequest` carries its order cloids, `ActionSender` maps a rejected status back to its cloid and fires an app-supplied callback → `oms.on_reject` drops the order so the diff re-places it. Race-free. Unit-tested. — OMS §6
- [x] **Dead-man's switch made optional** — HL volume-gates `scheduleCancel` ($1M traded); `[dead_man].enabled=false` on a fresh account. — HYPERLIQUID §10
- [x] **Clean order lifecycle** — cancel all resting (`openOrders`→cancel by oid, REST) on **startup** and on **`SIGINT` graceful shutdown**; no orphan accumulation. Verified on testnet (n→0). — RUNTIME §8
- [x] **userFills snapshot skip** — the `isSnapshot` backfill is no longer folded as live fills (was double-counting inventory + colliding cloids). — HYPERLIQUID §3.2
- [x] **Inventory correctness via authoritative poll** — the control plane's periodic `clearinghouseState` poll is inventory's source of truth: each cycle it pushes every managed instrument's authoritative `szi` onto the (now generalized) feedback ring as `EngineFeedback::Assign`; the spinner applies it via `Pipeline::set_inventory`. Engine inventory self-corrects continuously, **including across reconnects** — the `isSnapshot`-drops-mid-disconnect-fills drift is closed without replaying backfill. — OMS §6
- [x] **Inventory skew** — the `Micropricer` now leans quotes by an AS/GLFT reservation `r = micro − k·q` (config coefficient, default 0), built on the corrected inventory above. — MARKET_MAKING §1.3
- [x] **Observability**: Grafana "Trading" dashboard live (account value, position, uPnL, fill/reject rates, `engine_inventory` vs `position_szi`); `vitals::serve` on `trade`; tiered `RUST_LOG` (`navier`/`hyperliquid` crates). — OBSERVABILITY.md
- [ ] **Follow-up — believed-resting reconcile on mid-session reconnect.** Inventory is now polled-authoritative, but believed _resting orders_ are not re-seeded from `openOrders` on a mid-session WS reconnect; stale beliefs self-heal wastefully via `on_reject` (modify-churn, burns rate-limit). Re-seed believed-resting from `openOrders` on (re)connect. — OMS §6
- [ ] **Gate before mainnet — clean long soak on a non-sleeping host.** The dev Mac sleeps, suspending soaks; no trustworthy multi-hour run exists. Run a 24–48h testnet soak on an always-on box and confirm real-reconnect recovery, `engine_inventory` tracking `position_szi`, and bounded reject rate before any mainnet enablement.
