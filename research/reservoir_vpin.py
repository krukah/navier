"""Refit the VPIN volume-bucket size V from Reservoir's Hyperliquid fills (RESEARCH §1.5).

ELO convention: V = (average daily traded volume) / 50, per asset, in notional USDC (matching
`SubstrateConfig::with_vpin_bucket`). The volume is **one-sided** traded notional — Reservoir's
`all` fills record BOTH counterparties (a buy fill and a sell fill per trade), so `sum(price*size)`
is 2× the traded volume and we halve it. (Verified: buy-side notional == sell-side == total/2.)

Reads the requester-pays Parquet directly over S3 with DuckDB — column/row projection via ranged
reads, so it transfers a few hundred MB, not the ~2.5 GB of full daily files. A research-layer
tool (not stdlib, like the Polars lake path); run with `uv` so nothing is installed system-wide:

    AWS_PROFILE=<personal-profile> uv run --with duckdb python3 research/reservoir_vpin.py [YYYY-MM-DD ...]

Defaults to the 2026-05-26..06-01 week (the same week as the OFI β fit). Prints JSON: per-asset
daily notional + the VPIN bucket. Requester-pays egress is ~cents.
"""

from __future__ import annotations

import json
import sys

BUCKETS_PER_DAY = 50  # ELO: V = avg daily volume / 50
DEX = "hyperliquid"
COINS = ("BTC", "ETH", "SOL")
BASE = "s3://hydromancer-reservoir/by_dex/{dex}/fills/perp/all"
DEFAULT_WEEK = [
    "2026-05-26", "2026-05-27", "2026-05-28", "2026-05-29", "2026-05-30", "2026-05-31", "2026-06-01",
]


def bucket_usd(total_both_sides_notional: float, ndays: int) -> float:
    """VPIN bucket V (notional USDC): one-sided daily volume / 50. The argument is `sum(price*size)`
    over all fills (both counterparties); halve it for the traded volume, average over the days."""
    one_sided_daily = (total_both_sides_notional / 2.0) / ndays
    return one_sided_daily / BUCKETS_PER_DAY


def fit(dates: list[str]) -> dict:
    """Aggregate fills over `dates` and derive each asset's daily notional + VPIN bucket."""
    import duckdb

    con = duckdb.connect()
    con.execute("INSTALL httpfs; LOAD httpfs; CREATE SECRET (TYPE S3, PROVIDER CREDENTIAL_CHAIN);")
    con.execute("SET s3_requester_pays=true;")  # the bucket bills the requester
    urls = [f"{BASE.format(dex=DEX)}/date={d}/fills.parquet" for d in dates]
    coins = ",".join(f"'{c}'" for c in COINS)
    rows = con.execute(
        f"SELECT coin, count(*) fills, sum(price*size)::DOUBLE total FROM read_parquet(?) "
        f"WHERE coin IN ({coins}) GROUP BY coin ORDER BY coin",
        [urls],
    ).fetchall()
    return {
        "dex": DEX,
        "span": f"{dates[0]}..{dates[-1]}",
        "days": len(dates),
        "assets": {
            c: {
                "fills": n,
                "daily_notional_usd": round((tot / 2.0) / len(dates), 2),
                "vpin_bucket_usd": round(bucket_usd(tot, len(dates)), 2),
            }
            for c, n, tot in rows
        },
        "note": "one-sided volume (fills double-count both counterparties → /2); V = daily/50 (ELO).",
    }


def main(dates: list[str]) -> None:
    print(json.dumps(fit(dates or DEFAULT_WEEK), indent=2))


if __name__ == "__main__":
    main(sys.argv[1:])
