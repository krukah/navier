"""Calibrate the SIGNALS §10 priors from a recorded session.

Turns a captured journal into data-grounded values for the substrate's injected parameters,
replacing the dev/paper defaults. v1 fits what the *market-data* stream alone determines (no
recorded signal outputs needed): the VPIN volume-bucket size `V` (ELO convention), and
volatility / spread summary statistics that sanity-check the σ and microprice priors.

Pure stdlib over the tier-1 journal (a session fits in memory) — no Polars, so it runs and is
tested anywhere. The Polars `lake` path is for heavier multi-day scans. Deferred to a later
pass (they need the recorded Rust signal outputs, SIGNALS §9.3, not just market data): the
OFI→Δmid impact slope `β`/R² (§4.4) and the microprice `g(I,S)` Markov-chain estimate (§2.3).

Run:  python3 research/calibrate.py <file.journal>
"""

from __future__ import annotations

import json
import os
import statistics
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import navier_journal as nj

BUCKETS_PER_DAY = 50  # ELO VPIN convention: bucket V = (avg daily volume) / 50
SECONDS_PER_DAY = 86_400.0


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


def main(path: str) -> None:
    print(json.dumps(calibrate(nj.load(path)), indent=2))


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: python3 calibrate.py <file.journal>")
    main(sys.argv[1])
