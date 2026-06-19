"""Calibrate the SIGNALS §10 priors from a recorded session.

Turns a captured journal into data-grounded values for the substrate's injected parameters,
replacing the dev/paper defaults. Two input tiers:

  - market data alone (the journal): the VPIN volume-bucket size `V` (ELO convention), and
    volatility / spread summary statistics that sanity-check the σ and microprice priors.
  - recorded signal outputs (a `navier signals` CSV, SIGNALS §9.3): the OFI→Δmid price-impact
    slope `β`/R² (§4.4) — see `ofi_impact`. Reading Rust's recorded OFI (not recomputing it) is
    the parity contract. Pass the CSV as the optional second argument.

Pure stdlib over the tier-1 journal + CSV (a session fits in memory) — no Polars, so it runs and
is tested anywhere. The Polars `lake` path is for heavier multi-day scans. Still deferred (a
bigger estimation): the microprice `g(I,S)` Markov-chain estimate (§2.3).

Run:  python3 research/calibrate.py <file.journal> [signals.csv]
"""

from __future__ import annotations

import csv
import json
import os
import statistics
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import navier_journal as nj

BUCKETS_PER_DAY = 50  # ELO VPIN convention: bucket V = (avg daily volume) / 50
SECONDS_PER_DAY = 86_400.0
OFI_WINDOW_SECS = 10.0  # SIGNALS §10 OFI rolling window (= the impact-regression interval)
NS_PER_SEC = 1_000_000_000


def span_seconds(records: list) -> float:
    """Wall-clock span of the session, in seconds (the only cross-record absolute clock)."""
    walls = [r.stamps.wall for r in records]
    return (max(walls) - min(walls)) / 1000.0 if len(walls) >= 2 else 0.0


def mid_series(records: list) -> list[float]:
    """Time-ordered mid prices from BBO + snapshot records (records are already in event order)."""
    mids = []
    for r in records:
        if isinstance(r, nj.Bbo) and r.bid and r.ask:
            mids.append((r.bid[0] + r.ask[0]) / 2.0)
        elif isinstance(r, nj.L2Snapshot) and r.bids and r.asks:
            mids.append((max(r.bids)[0] + min(r.asks)[0]) / 2.0)
    return mids


def realized_vol(mids: list[float]) -> float | None:
    """Population stdev of consecutive mid log-returns (σ in return space, per sample)."""
    import math

    returns = [math.log(b / a) for a, b in zip(mids, mids[1:]) if a > 0 and b > 0]
    return statistics.pstdev(returns) if len(returns) >= 2 else None


def calibrate_asset(records: list, span: float) -> dict:
    """The per-instrument calibration estimates + summary stats."""
    trades = [r for r in records if isinstance(r, nj.Trade)]
    notional = sum(t.price * t.qty for t in trades)
    daily_notional = notional * SECONDS_PER_DAY / span if span > 0 else None
    mids = mid_series(records)
    spreads = [
        r.ask[0] - r.bid[0] for r in records if isinstance(r, nj.Bbo) and r.bid and r.ask
    ]
    return {
        "trade_count": len(trades),
        "trade_notional_usd": round(notional, 2),
        "session_notional_per_day_est_usd": round(daily_notional, 2) if daily_notional else None,
        # The fit: VPIN bucket size (notional USDC), n stays 50, σ_ΔP window = n (SIGNALS §10).
        "vpin_bucket_usd": round(daily_notional / BUCKETS_PER_DAY, 2) if daily_notional else None,
        # Sanity for the σ priors (return-space realized vol per mid sample) + spread context.
        "mid_samples": len(mids),
        "realized_vol_per_sample": realized_vol(mids),
        "mean_spread": round(statistics.fmean(spreads), 6) if spreads else None,
    }


def read_signals(path: str) -> list[dict]:
    """Load a `navier signals` CSV (the recorded Rust signal output, SIGNALS §9.3). Cells are
    raw strings — empty for an absent optional feature; callers parse the columns they use."""
    with open(path, newline="") as fh:
        return list(csv.DictReader(fh))


def _cell(s: str | None) -> float | None:
    """A possibly-empty signal-CSV cell as a float (`None` when the feature was absent)."""
    return float(s) if s else None


def _ols(xs: list[float], ys: list[float]) -> dict:
    """Ordinary least squares `y = β·x + α` with R². Degenerate (n<3 or no x/y variance) ⇒ Nones."""
    n = len(xs)
    if n < 3:
        return {"beta": None, "intercept": None, "r2": None, "n": n}
    mx, my = statistics.fmean(xs), statistics.fmean(ys)
    sxx = sum((x - mx) ** 2 for x in xs)
    syy = sum((y - my) ** 2 for y in ys)
    sxy = sum((x - mx) * (y - my) for x, y in zip(xs, ys))
    if sxx == 0 or syy == 0:
        return {"beta": None, "intercept": None, "r2": None, "n": n}
    beta = sxy / sxx
    return {
        "beta": beta,
        "intercept": my - beta * mx,
        "r2": round(sxy * sxy / (sxx * syy), 4),
        "n": n,
    }


def ofi_impact(signal_rows, window_secs: float = OFI_WINDOW_SECS) -> dict:
    """The Cont-Kukanov-Stoikov price-impact slope `β` (§4.4), per asset, from recorded signal
    outputs. Sample `(mid, OFI)` on a **non-overlapping** grid spaced one OFI window apart — so
    each sample's rolling OFI is the net order flow over one interval and `Δmid` is the
    contemporaneous mid change — then regress `Δmid = β·OFI + α`. `β` is the price move per unit
    net flow; `α≈0` and high R² mean OFI explains the move. Non-overlapping intervals keep the
    samples independent (overlapping windows inflate R²). `t_mono` is nanoseconds.

    Single-pass and streaming: `signal_rows` is any iterable of row dicts, and only the grid
    samples (one per window) are retained — so a multi-million-row archive CSV fits in memory."""
    window_ns = int(window_secs * NS_PER_SEC)
    samples: dict[str, list[tuple[float, float]]] = {}  # asset -> [(mid, OFI) per grid boundary]
    next_t: dict[str, int] = {}
    for r in signal_rows:
        mid, ofi = _cell(r["mid"]), _cell(r["ofi"])
        if mid is None or ofi is None:
            continue
        a, t = r["asset"], int(r["t_mono"])
        if a not in next_t or t >= next_t[a]:
            samples.setdefault(a, []).append((mid, ofi))
            next_t[a] = t + window_ns
    out: dict[str, dict] = {}
    for asset, s in sorted(samples.items()):
        xs = [ofi for _, ofi in s[1:]]
        ys = [s[k][0] - s[k - 1][0] for k in range(1, len(s))]
        out[asset] = _ols(xs, ys)
    return out


def ofi_impact_path(path: str, window_secs: float = OFI_WINDOW_SECS) -> dict:
    """`ofi_impact` over a signal CSV, streamed from disk (never fully materialized)."""
    with open(path, newline="") as fh:
        return ofi_impact(csv.DictReader(fh), window_secs)


def calibrate(records: list) -> dict:
    """Per-asset calibration over the whole session."""
    span = span_seconds(records)
    by_asset: dict[int, list] = {}
    for r in records:
        by_asset.setdefault(r.asset, []).append(r)
    return {
        "span_seconds": round(span, 3),
        "assets": {str(a): calibrate_asset(rs, span) for a, rs in sorted(by_asset.items())},
        "note": "vpin_bucket_usd replaces SubstrateConfig.vpin_bucket; n=50, σ_ΔP window=n. "
        "OFI β (§4.4) and microprice g(I,S) (§2.3) need recorded signal outputs — later pass.",
    }


def main(path: str, signals: str | None) -> None:
    report = calibrate(nj.load(path))
    if signals:
        report["ofi_impact"] = ofi_impact_path(signals)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    if not 2 <= len(sys.argv) <= 3:
        sys.exit("usage: python3 calibrate.py <file.journal> [signals.csv]")
    main(sys.argv[1], sys.argv[2] if len(sys.argv) == 3 else None)
