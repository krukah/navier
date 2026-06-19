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

FIXTURES = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures")
JOURNAL = os.path.join(FIXTURES, "reference.journal")
SIGNALS = os.path.join(FIXTURES, "reference.signals.csv")


def eq(name, got, want):
    if got != want:
        raise AssertionError(f"{name}: got {got!r}, want {want!r}")


def test_market_data_calibration() -> None:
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


def test_ofi_impact_math() -> None:
    """OLS exactness on a synthetic trajectory where Δmid ≡ 2·OFI: β=2, α=0, R²=1.
    Rows are spaced >1 OFI window apart in `t_mono`, so each is its own grid sample."""
    step, mids = calibrate.NS_PER_SEC * 11, [100.0]
    ofis = [0.0, 3.0, -1.0, 5.0, 2.0]  # first OFI is the seed sample (unpaired)
    for o in ofis[1:]:
        mids.append(mids[-1] + 2.0 * o)
    rows = [
        {"asset": "0", "t_mono": str(k * step), "mid": str(mids[k]), "ofi": str(ofis[k])}
        for k in range(len(ofis))
    ]
    fit = calibrate.ofi_impact(rows)["0"]
    eq("n", fit["n"], 4)
    if abs(fit["beta"] - 2.0) > 1e-9 or abs(fit["intercept"]) > 1e-9 or fit["r2"] != 1.0:
        raise AssertionError(f"OLS not exact: {fit}")
    print(f"ofi_impact OK — β={fit['beta']}, R²={fit['r2']}, n={fit['n']}")


def test_ofi_impact_over_recorded_signals() -> None:
    """The recorded-signal-output path: read a real `navier signals` CSV and regress. The
    reference session is 3 ms (one grid sample), so the fit is structurally degenerate (n<3 ⇒
    β None) — this asserts the read+regress path runs and shapes its output, not tuned numbers."""
    rows = calibrate.read_signals(SIGNALS)
    eq("signal asset", sorted({r["asset"] for r in rows}), ["0"])
    fit = calibrate.ofi_impact(rows)["0"]
    if fit["n"] >= 3 or fit["beta"] is not None:
        raise AssertionError(f"degenerate fit expected on the 3ms reference: {fit}")
    print(f"recorded-signals OK — {len(rows)} rows, degenerate fit n={fit['n']}")


def main() -> None:
    test_market_data_calibration()
    test_ofi_impact_math()
    test_ofi_impact_over_recorded_signals()


if __name__ == "__main__":
    try:
        main()
    except (AssertionError, OSError, ValueError, KeyError) as e:
        sys.exit(f"calibrate test FAILED: {e}")
