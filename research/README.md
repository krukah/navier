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

TODO: tier-2 Parquet *lake* + Polars analysis; an automated parity test on a committed
reference session (Gate 1 #3).
