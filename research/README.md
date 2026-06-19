# research

Python side of the live/sim/research parity (ADR-0003). Reads the recorded journal and
computes features over it; a feature here must equal the one computed live in Rust.

[`navier_journal.py`](./navier_journal.py) — stdlib decoder for the tier-1 journal
(`crates/record`), matching the Rust encoding byte-for-byte. Hands rows to Polars when
installed; runs without it.

```sh
cargo run -p app -- record /tmp/btc.journal 30   # capture a session
python3 research/navier_journal.py /tmp/btc.journal
```

Parity is byte-level: the decoded frame counts match `navier replay`, and `microprice()`
reproduces the closed-form anchor `navier-book` exposes (SIGNALS §2.2). Format spec:
[`docs/RESEARCH.md`](../docs/RESEARCH.md) §1.

[`test_parity.py`](./test_parity.py) — the Gate 1 #3 parity check. Decodes the committed
[`fixtures/reference.journal`](./fixtures/) and asserts its counts + microprice equal
`fixtures/reference.expected.json` — the same object the Rust gate
(`crates/sim/tests/reference_journal.rs`) checks. Both read one set of bytes, so the Rust
live path and this reader provably agree. CI runs it; regenerate the fixture from Rust with
`REGEN_FIXTURE=1 cargo test -p sim --test reference_journal`.

```sh
python3 research/test_parity.py
```

[`transcode.py`](./transcode.py) — the journal → Parquet *lake* transcode (RESEARCH §1.3–1.4):
reads a journal, shapes records into per-stream columnar rows (pure stdlib), and writes
Hive-partitioned Parquet (`lake/market_data/stream=…/asset=…/dt=…/part-000.parquet`).
[`lake.py`](./lake.py) — Polars `scan_parquet` helpers over that layout. Both need
`pip install polars pyarrow`; the record→row shaping is stdlib and CI-tested
([`test_transcode.py`](./test_transcode.py)).

```sh
python3 research/transcode.py /tmp/btc.journal lake --assets BTC,ETH,SOL
```
