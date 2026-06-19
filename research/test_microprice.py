"""Unit test for the microprice forward-drift mechanics (stdlib, CI-runnable).

`microprice.report`/`load` run over a recorded CSV offline; this covers the per-bin sweep
`fit_asset` — imbalance bucketing, the forward-ΔM pointer, and g_sub aggregation — on a synthetic
series with a known answer.

Run:  python3 research/test_microprice.py
"""

from __future__ import annotations

import array
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import microprice as mp


def main() -> None:
    s = mp.NS_PER_SEC
    # Four ticks 1s apart; mid rises $1/s; imbalance pinned at 0.95 (bin 9); microprice = mid+0.5.
    t = array.array("q", [0, s, 2 * s, 3 * s])
    mid = array.array("d", [100.0, 101.0, 102.0, 103.0])
    imb = array.array("d", [0.95, 0.95, 0.95, 0.95])
    gsub = array.array("d", [0.5, 0.5, 0.5, 0.5])
    fit = mp.fit_asset(t, mid, imb, gsub, [s])  # one 1-second horizon
    b = mp.N_BINS - 1  # imbalance 0.95 lands in the top bin
    g = mp._mean(fit["gs"][b])
    dm = mp._mean(fit["dM"][0][b])
    if abs(g - 0.5) > 1e-9:
        raise AssertionError(f"g_sub mean: got {g}, want 0.5")
    if abs(dm - 1.0) > 1e-9:  # forward 1s drift is exactly +1.0
        raise AssertionError(f"ΔM(1s) mean: got {dm}, want 1.0")
    # Everything landed in the top imbalance bin; the others are empty.
    if fit["gs"][0][1] != 0 or fit["gs"][b][1] != 4:
        raise AssertionError(f"bucketing wrong: {[p[1] for p in fit['gs']]}")
    print(f"microprice OK — bin {b}: g_sub={g}, ΔM(1s)={dm}")


if __name__ == "__main__":
    try:
        main()
    except (AssertionError, ImportError) as e:
        sys.exit(f"microprice test FAILED: {e}")
