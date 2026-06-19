"""Polars load helpers over the Parquet lake (RESEARCH §1.4, §2).

Thin conveniences for lazily scanning the tier-2 lake `transcode.py` writes. Everything is a
Polars `LazyFrame` so a day-scale scan touches only the columns and row groups a query needs
(predicate/projection pushdown). Requires Polars + pyarrow.

    import lake
    trades = lake.scan("lake", "trades", asset="BTC", dt="2026-06-12").collect()
    book   = lake.scan("lake", "l2", asset="SOL").filter(pl.col("side") == "bid")
"""

from __future__ import annotations

import os

from transcode import STREAMS


def _require_polars():
    try:
        import polars as pl

        return pl
    except ImportError:
        raise SystemExit("lake helpers need Polars + pyarrow: pip install polars pyarrow")


def glob(lake_dir: str, stream: str, asset: str | None = None, dt: str | None = None) -> str:
    """The Hive-partitioned glob for a stream, optionally pinned to an asset and/or UTC date.
    Unpinned dimensions match all partitions (`*`)."""
    if stream not in STREAMS:
        raise ValueError(f"unknown stream {stream!r}; expected one of {STREAMS}")
    return os.path.join(
        lake_dir, "market_data", f"stream={stream}", f"asset={asset or '*'}", f"dt={dt or '*'}", "*.parquet"
    )


def scan(lake_dir: str, stream: str, asset: str | None = None, dt: str | None = None):
    """Lazily scan a stream from the lake, with the `asset`/`dt` partition columns restored
    (Hive partitioning carries them in the path). Returns a Polars `LazyFrame`."""
    pl = _require_polars()
    return pl.scan_parquet(glob(lake_dir, stream, asset, dt), hive_partitioning=True)
