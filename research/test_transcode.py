"""Transcode shaping test (RESEARCH §1.3–1.4).

Exercises the pure-stdlib record→row shaping over the committed reference journal, so it runs
in CI without Polars. If Polars + pyarrow are installed it additionally round-trips the lake
write and a `lake.scan`. Exits non-zero on any mismatch.

Run:  python3 research/test_transcode.py
"""

from __future__ import annotations

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import navier_journal as nj
import transcode

JOURNAL = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures", "reference.journal")


def eq(name, got, want):
    if got != want:
        raise AssertionError(f"{name}: got {got!r}, want {want!r}")


def approx(name, got, want, eps=1e-9):
    if abs(got - want) > eps:
        raise AssertionError(f"{name}: got {got}, want {want}")


def check_shaping() -> dict:
    rows = transcode.to_rows(nj.load(JOURNAL), symbols=["BTC"])
    # The reference session: a 3×3 L2 snapshot (6 level rows), 1 trade, 1 BBO, 1 asset-ctx.
    eq("l2 rows", len(rows["l2"]), 6)
    eq("trade rows", len(rows["trades"]), 1)
    eq("bbo rows", len(rows["bbo"]), 1)
    eq("asset_ctx rows", len(rows["asset_ctx"]), 1)

    # Every row partitions to the same UTC date (the wall anchor is 2023-11-14) and asset BTC.
    for stream_rows in rows.values():
        for r in stream_rows:
            eq("asset partition", r["asset"], "BTC")
            eq("dt partition", r["dt"], "2023-11-14")

    # Long-format L2 keeps levels best-first: bid level 0 is the top bid.
    top_bid = rows["l2"][0]
    eq("l2 side", top_bid["side"], "bid")
    eq("l2 level", top_bid["level"], 0)
    approx("l2 top bid px", top_bid["px"], 100.0)

    trade = rows["trades"][0]
    eq("trade side", trade["side"], "ask")
    approx("trade px", trade["px"], 100.5)

    ctx = rows["asset_ctx"][0]
    approx("ctx oracle", ctx["oracle"], 100.25)
    approx("ctx mark", ctx["mark"], 100.30)
    approx("ctx funding", ctx["funding"], 0.0000125)
    return rows


def check_lake_roundtrip(rows: dict) -> str:
    try:
        import polars  # noqa: F401
    except ImportError:
        return "skipped lake round-trip (Polars not installed)"

    import tempfile

    import lake

    with tempfile.TemporaryDirectory() as lake_dir:
        parts = transcode.write_lake(rows, lake_dir)
        eq("part files", parts, 4)  # one per non-empty stream, single asset/date
        trades = lake.scan(lake_dir, "trades", asset="BTC").collect()
        eq("scanned trades", trades.height, 1)
        approx("scanned trade px", trades["px"][0], 100.5)
        eq("hive asset column restored", trades["asset"][0], "BTC")
    return "lake round-trip OK"


def main() -> None:
    rows = check_shaping()
    print(f"transcode shaping OK — {sum(len(v) for v in rows.values())} rows; {check_lake_roundtrip(rows)}")


if __name__ == "__main__":
    try:
        main()
    except (AssertionError, OSError, ValueError) as e:
        sys.exit(f"transcode test FAILED: {e}")
