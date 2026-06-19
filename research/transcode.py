"""Journal → Parquet transcode (RESEARCH §1.3–1.4).

The deterministic, idempotent offline step that turns a tier-1 journal (the crash-tolerant
binary capture format, `crates/record`) into the tier-2 Parquet *lake* the research layer
scans with Polars. Re-running it over the same journal reproduces the same lake.

Kept in Python — the read side is columnar and Polars-native (ADR-0003), and the Rust live
crates stay lean (no arrow/parquet dependency on the latency path). The record→row shaping is
pure stdlib (and unit-tested); only the final Parquet write needs Polars + pyarrow.

Lake layout (RESEARCH §1.4), Hive-partitioned so `scan_parquet` globs and pushes down:

    lake/market_data/stream=<l2|bbo|trades|asset_ctx>/asset=<id>/dt=<UTC date>/part-000.parquet

`dt` is the UTC date of each event's **wall** clock. `asset=` is the symbol when an
index→symbol map is supplied (`--assets BTC,ETH,SOL`), else the raw `AssetId` index — the
journal does not yet carry the instrument set (RESEARCH §1.3 TODO).

Usage:  python3 transcode.py <file.journal> <lake_dir> [--assets BTC,ETH,SOL]
"""

from __future__ import annotations

import os
import sys
from datetime import datetime, timezone

import navier_journal as nj

STREAMS = ("l2", "bbo", "trades", "asset_ctx")


def _dt(wall_ms: int) -> str:
    """UTC date partition key from a wall-clock millisecond stamp."""
    return datetime.fromtimestamp(wall_ms / 1000, tz=timezone.utc).strftime("%Y-%m-%d")


def _asset(index: int, symbols: list[str] | None) -> str:
    """Partition value for an asset: the configured symbol, else the raw index."""
    if symbols and index < len(symbols):
        return symbols[index]
    return str(index)


def to_rows(records: list, symbols: list[str] | None = None) -> dict[str, list[dict]]:
    """Shape decoded journal records into flat per-stream rows (pure stdlib). Each row carries
    its `asset`/`dt` partition keys plus the three clocks and the stream's columns. L2 is
    emitted long — one row per level — which Polars filters and groups cleanly."""
    rows: dict[str, list[dict]] = {s: [] for s in STREAMS}
    for r in records:
        s = r.stamps
        base = {"asset": _asset(r.asset, symbols), "dt": _dt(s.wall), "mono": s.mono, "wall": s.wall, "venue": s.venue}
        if isinstance(r, nj.Trade):
            rows["trades"].append({**base, "side": r.side, "px": r.price, "sz": r.qty})
        elif isinstance(r, nj.Bbo):
            bid, ask = r.bid or (None, None), r.ask or (None, None)
            rows["bbo"].append({**base, "bid_px": bid[0], "bid_sz": bid[1], "ask_px": ask[0], "ask_sz": ask[1]})
        elif isinstance(r, nj.AssetCtx):
            rows["asset_ctx"].append({**base, "oracle": r.oracle, "mark": r.mark, "funding": r.funding})
        elif isinstance(r, nj.L2Snapshot):
            for side, levels in (("bid", r.bids), ("ask", r.asks)):
                for level, (px, sz) in enumerate(levels):
                    rows["l2"].append({**base, "side": side, "level": level, "px": px, "sz": sz})
    return rows


def write_lake(rows: dict[str, list[dict]], lake_dir: str) -> int:
    """Write per-stream rows to the Hive-partitioned Parquet lake, one part file per
    (stream, asset, dt). Idempotent: re-running overwrites the same parts. Returns the number
    of part files written. Requires Polars + pyarrow."""
    try:
        import polars as pl
    except ImportError:
        raise SystemExit("transcode needs Polars + pyarrow: pip install polars pyarrow")

    written = 0
    for stream, stream_rows in rows.items():
        if not stream_rows:
            continue
        frame = pl.DataFrame(stream_rows)
        for (asset, dt), part in frame.group_by("asset", "dt", maintain_order=True):
            path = os.path.join(lake_dir, "market_data", f"stream={stream}", f"asset={asset}", f"dt={dt}")
            os.makedirs(path, exist_ok=True)
            part.drop("asset", "dt").write_parquet(os.path.join(path, "part-000.parquet"))
            written += 1
    return written


def main(journal: str, lake_dir: str, symbols: list[str] | None) -> None:
    rows = to_rows(nj.load(journal), symbols)
    counts = ", ".join(f"{s} {len(rows[s])}" for s in STREAMS if rows[s])
    parts = write_lake(rows, lake_dir)
    print(f"{journal} → {lake_dir}: {parts} part files ({counts})")


if __name__ == "__main__":
    args = sys.argv[1:]
    symbols = None
    if "--assets" in args:
        i = args.index("--assets")
        symbols = args[i + 1].split(",")
        args = args[:i] + args[i + 2 :]
    if len(args) != 2:
        sys.exit("usage: python3 transcode.py <file.journal> <lake_dir> [--assets BTC,ETH,SOL]")
    main(args[0], args[1], symbols)
