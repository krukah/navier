"""Unit test for the Reservoir VPIN bucket arithmetic (stdlib, CI-runnable).

`reservoir_vpin.fit` hits requester-pays S3 via DuckDB and is exercised offline, not in CI; this
covers the pure `bucket_usd` reduction (double-count halving + ELO daily/50) that turns a fill
notional sum into the calibrated bucket.

Run:  python3 research/test_reservoir.py
"""

from __future__ import annotations

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import reservoir_vpin as rv


def main() -> None:
    # 7 days, $700B of fills (both sides) ⇒ one-sided $350B ⇒ $50B/day ⇒ /50 = $1B bucket.
    got = rv.bucket_usd(700e9, 7)
    if abs(got - 1e9) > 1e-3:
        raise AssertionError(f"bucket_usd: got {got}, want 1e9")
    # Halving is real: doubling the (both-sides) input doubles the bucket.
    if abs(rv.bucket_usd(1400e9, 7) - 2e9) > 1e-3:
        raise AssertionError("bucket_usd not linear in input")
    print(f"reservoir OK — bucket_usd(700e9, 7) = ${got:,.0f}")


if __name__ == "__main__":
    try:
        main()
    except (AssertionError, ImportError) as e:
        sys.exit(f"reservoir test FAILED: {e}")
