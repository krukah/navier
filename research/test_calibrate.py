"""Calibration smoke over the committed reference journal (stdlib, CI-runnable).

Exercises the calibration code paths on the tiny reference session — the values are degenerate
(one trade, a 3 ms span), so this asserts structure + the data-only arithmetic, not tuned
numbers. Real calibration runs on a captured mainnet session (research/capture.sh).

Run:  python3 research/test_calibrate.py
"""

from __future__ import annotations

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import calibrate
import navier_journal as nj

JOURNAL = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures", "reference.journal")


def eq(name, got, want):
    if got != want:
        raise AssertionError(f"{name}: got {got!r}, want {want!r}")


def main() -> None:
    report = calibrate.calibrate(nj.load(JOURNAL))
    btc = report["assets"]["0"]
    # The reference session: one trade (ask 100.5 × 1.0 ⇒ $100.5 notional), asset 0.
    eq("asset count", list(report["assets"].keys()), ["0"])
    eq("trade_count", btc["trade_count"], 1)
    if abs(btc["trade_notional_usd"] - 100.5) > 1e-6:
        raise AssertionError(f"trade_notional: {btc['trade_notional_usd']}")
    # A positive span ⇒ a daily extrapolation and a VPIN bucket are produced.
    if report["span_seconds"] <= 0 or btc["vpin_bucket_usd"] is None or btc["vpin_bucket_usd"] <= 0:
        raise AssertionError(f"vpin_bucket not produced: {btc}")
    # Mid samples come from the snapshot + BBO (2), flat ⇒ zero realized vol.
    if btc["mid_samples"] < 2:
        raise AssertionError(f"mid_samples: {btc['mid_samples']}")
    print(f"calibrate OK — span {report['span_seconds']}s, BTC vpin_bucket ${btc['vpin_bucket_usd']}")


if __name__ == "__main__":
    try:
        main()
    except (AssertionError, OSError, ValueError, KeyError) as e:
        sys.exit(f"calibrate test FAILED: {e}")
