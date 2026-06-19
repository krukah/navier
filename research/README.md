# research

Fixtures and capture helpers for the Rust research layer. The research **code** is the
[`research`](../crates/research) crate (binary `navier-research`); this directory now holds only
the committed parity fixture and the capture script.

> **Note (2026-06-19).** This was the Python side of ADR-0003. The calibration/research tools were
> ported to Rust for one toolchain — see [`docs/RESEARCH.md`](../docs/RESEARCH.md). `navier`
> (live/record/replay/signals) and `navier-research` (calibrate/transcode/scan/vpin/microprice)
> replace them. The only Python that remains is [`viz.py`](./viz.py), a standalone, stdlib-only
> doc-figure generator (no calibration role).

## Layout

- [`fixtures/`](./fixtures/) — the committed reference session: `reference.journal` (byte-reproducible
  from `crates/sim/tests/reference_journal.rs`), `reference.expected.json`, `reference.signals.csv`.
  Read by both the Rust parity gate and the `research` crate's tests.
- [`capture.sh`](./capture.sh) — records the public mainnet WS to a journal (wraps `navier record`;
  no signing — inside the BUILD.md stop line).
- [`viz.py`](./viz.py) + [`figures/`](./figures/) — stdlib SVG/GIF/MP4 figures (CVD/OFI/VPIN/microprice)
  from a `navier signals` CSV, via `rsvg-convert` + `ffmpeg`. Documentation visuals; not part of the
  calibration pipeline.

## Calibration workflow

Read-only, no account/keys. Capture a session, then fit the SIGNALS §10 priors:

```sh
bash research/capture.sh 600                                            # 10 min of mainnet → data/journal/…
cargo run -p app -- signals <session>.journal /tmp/sig.csv              # recorded Rust signal output (SIGNALS §9.3)
cargo run -p research -- calibrate <session>.journal /tmp/sig.csv       # → suggested priors (JSON report)
```

`calibrate` fits the VPIN bucket `V` (ELO convention) + vol/spread stats from the journal, and the
OFI impact slope `β`/R² (§4.4) from the signals CSV. **Calibrate on mainnet** (real flow) — testnet
liquidity is too thin to fit on.

Other `navier-research` subcommands:

```sh
cargo run -p research -- transcode <session>.journal data/lake --assets BTC,ETH,SOL  # journal → Parquet lake
cargo run -p research -- scan data/lake trades BTC                                   # lazy lake scan
cargo run -p research -- vpin 2026-05-26 2026-05-27 …                                # Reservoir S3 VPIN refit (AWS_PROFILE=…)
cargo run -p research -- microprice /tmp/sig.csv                                     # forward-drift validation of g(I,S)
```

Format spec and the full research model: [`docs/RESEARCH.md`](../docs/RESEARCH.md).
