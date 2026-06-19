//! Port of `research/reservoir_vpin.py` — refit the VPIN volume-bucket `V` from Reservoir's
//! Hyperliquid fills (RESEARCH §1.5).
//!
//! ELO convention: `V = (average daily traded volume) / 50`, per asset, in notional USDC. The
//! volume is **one-sided** — Reservoir's `all` fills record both counterparties (a buy fill and
//! a sell fill per trade), so `sum(price·size)` is 2× traded volume and we halve it.
//!
//! Reads the requester-pays Parquet directly over S3 with DuckDB (column/row projection via
//! ranged reads, so it transfers a few hundred MB, not the ~2.5 GB of full daily files). The
//! S3 path is offline and not CI-tested; only [`bucket_usd`] is unit-tested. Credentials come
//! from the standard chain (set `AWS_PROFILE`); requester-pays egress is ~cents.

use anyhow::{Context, Result};
use serde_json::{Value, json};

const BUCKETS_PER_DAY: f64 = 50.0; // ELO: V = avg daily volume / 50
const DEX: &str = "hyperliquid";
const COINS: [&str; 3] = ["BTC", "ETH", "SOL"];
const BASE: &str = "s3://hydromancer-reservoir/by_dex/hyperliquid/fills/perp/all";

/// The week that backs `config/calibration.toml` v4 (same week as the OFI β fit).
pub const DEFAULT_WEEK: [&str; 7] = [
    "2026-05-26",
    "2026-05-27",
    "2026-05-28",
    "2026-05-29",
    "2026-05-30",
    "2026-05-31",
    "2026-06-01",
];

/// VPIN bucket `V` (notional USDC): one-sided daily volume / 50. `both_sides` is `sum(price·size)`
/// over all fills (both counterparties), so it is halved for traded volume, then averaged over
/// `days`.
pub fn bucket_usd(both_sides: f64, days: usize) -> f64 {
    let one_sided_daily = (both_sides / 2.0) / days as f64;
    one_sided_daily / BUCKETS_PER_DAY
}

/// Aggregate fills over `dates` and derive each asset's daily notional + VPIN bucket, as the
/// JSON `reservoir_vpin.py` prints. Hits requester-pays S3 via DuckDB.
pub fn fit(dates: &[&str]) -> Result<Value> {
    let con = duckdb::Connection::open_in_memory().context("open DuckDB")?;
    con.execute_batch(
        "INSTALL httpfs; LOAD httpfs; \
         CREATE SECRET (TYPE S3, PROVIDER CREDENTIAL_CHAIN); \
         SET s3_requester_pays=true;",
    )
    .context("configure DuckDB httpfs / requester-pays")?;
    let urls: Vec<String> = dates
        .iter()
        .map(|d| format!("{BASE}/date={d}/fills.parquet"))
        .collect();
    let coins = COINS.map(|c| format!("'{c}'")).join(",");
    let sql = format!(
        "SELECT coin, count(*) AS fills, sum(price*size)::DOUBLE AS total \
         FROM read_parquet(['{}']) WHERE coin IN ({coins}) GROUP BY coin ORDER BY coin",
        urls.join("','")
    );
    let mut stmt = con.prepare(&sql)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, f64>(2)?,
            ))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let days = dates.len();
    let assets: serde_json::Map<String, Value> = rows
        .into_iter()
        .map(|(coin, fills, total)| {
            let v = json!({
                "fills": fills,
                "daily_notional_usd": round2((total / 2.0) / days as f64),
                "vpin_bucket_usd": round2(bucket_usd(total, days)),
            });
            (coin, v)
        })
        .collect();
    Ok(json!({
        "dex": DEX,
        "span": format!("{}..{}", dates.first().copied().unwrap_or(""), dates.last().copied().unwrap_or("")),
        "days": days,
        "assets": assets,
        "note": "one-sided volume (fills double-count both counterparties → /2); V = daily/50 (ELO).",
    }))
}

/// Round to 2 decimal places (the JSON report's presentation rounding).
fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_usd_halves_and_divides_by_fifty() {
        // 7 days, $700B both-sides ⇒ one-sided $350B ⇒ $50B/day ⇒ /50 = $1B bucket.
        assert!((bucket_usd(700e9, 7) - 1e9).abs() < 1e-3);
        // Halving is real: doubling the both-sides input doubles the bucket.
        assert!((bucket_usd(1400e9, 7) - 2e9).abs() < 1e-3);
    }
}
