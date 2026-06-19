"""Cross-language parity gate (Gate 1 #3, RESEARCH §4.3).

Decodes the committed reference journal with the stdlib reader and asserts the decoded
frame counts, the first snapshot's reconstructed touch + closed-form microprice (SIGNALS
§2.2), and the asset-ctx values all equal `reference.expected.json` — the same object the
Rust gate (`crates/sim/tests/reference_journal.rs`) checks. Agreement on one set of bytes
is what live/research parity means.

Run:  python3 research/test_parity.py   (exits non-zero on any mismatch)
"""

from __future__ import annotations

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import navier_journal as nj

FIXTURES = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures")
JOURNAL = os.path.join(FIXTURES, "reference.journal")
EXPECTED = os.path.join(FIXTURES, "reference.expected.json")
EPS = 1e-9


def approx(name: str, got: float, want: float) -> None:
    if abs(got - want) > EPS:
        raise AssertionError(f"{name}: got {got}, want {want}")


def eq(name: str, got, want) -> None:
    if got != want:
        raise AssertionError(f"{name}: got {got}, want {want}")


def main() -> None:
    exp = json.load(open(EXPECTED))
    records = nj.load(JOURNAL)
    snaps = [r for r in records if isinstance(r, nj.L2Snapshot)]
    bbos = [r for r in records if isinstance(r, nj.Bbo)]
    trades = [r for r in records if isinstance(r, nj.Trade)]
    ctxs = [r for r in records if isinstance(r, nj.AssetCtx)]

    counts = exp["counts"]
    eq("frames", len(records), exp["frames"])
    eq("counts.l2_snapshot", len(snaps), counts["l2_snapshot"])
    eq("counts.bbo", len(bbos), counts["bbo"])
    eq("counts.trade", len(trades), counts["trade"])
    eq("counts.asset_ctx", len(ctxs), counts["asset_ctx"])

    fs = exp["first_snapshot"]
    snap = snaps[0]
    (pb, vb), (pa, va) = max(snap.bids), min(snap.asks)
    approx("best_bid_px", pb, fs["best_bid_px"])
    approx("best_bid_qty", vb, fs["best_bid_qty"])
    approx("best_ask_px", pa, fs["best_ask_px"])
    approx("best_ask_qty", va, fs["best_ask_qty"])
    approx("imbalance", vb / (vb + va), fs["imbalance"])
    approx("microprice", nj.microprice(snap), fs["microprice"])
    approx("depth_imbalance", nj.depth_imbalance(snap, 5, 0.5), fs["depth_imbalance_l5_rho0_5"])

    actx, ctx = exp["asset_ctx"], ctxs[-1]
    approx("oracle", ctx.oracle, actx["oracle"])
    approx("mark", ctx.mark, actx["mark"])
    approx("funding_per_hr", ctx.funding, actx["funding_per_hr"])

    print(f"parity OK — {len(records)} frames, microprice {fs['microprice']} matches Rust")


if __name__ == "__main__":
    try:
        main()
    except (AssertionError, OSError, ValueError) as e:
        sys.exit(f"parity FAILED: {e}")
