//! Refit the VPIN volume-bucket `V` from Reservoir's Hyperliquid fills, ported from
//! `reservoir_vpin.py`. ELO convention: `V = (average daily traded volume) / 50` per asset, in
//! notional USDC. Reads the requester-pays Parquet over S3 with `DuckDB` (ranged reads, a few
//! hundred MB); credentials come from the standard chain (`AWS_PROFILE`). The S3 path is offline
//! and not CI-tested; only [`Reservoir::bucket_usd`] is.

use serde_json::{Value, json};

use crate::ResearchError;
use crate::num::{Real, Round};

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

/// A VPIN bucket refit over Reservoir's daily fill files for a set of dates.
pub struct Reservoir<'a> {
    dates: &'a [&'a str],
}

impl<'a> Reservoir<'a> {
    /// A refit over `dates` (`YYYY-MM-DD`).
    #[must_use]
    pub fn new(dates: &'a [&'a str]) -> Self {
        Self { dates }
    }

    /// VPIN bucket `V` (notional USDC): one-sided daily volume / 50. `both_sides` is
    /// `sum(price·size)` over all fills, which records both counterparties, so it is halved for
    /// traded volume, then averaged over `days`.
    #[must_use]
    pub fn bucket_usd(both_sides: f64, days: usize) -> f64 {
        let one_sided_daily = (both_sides / 2.0) / days.real();
        one_sided_daily / BUCKETS_PER_DAY
    }

    /// Aggregate fills over the dates and derive each asset's daily notional + VPIN bucket, as
    /// the JSON `reservoir_vpin.py` prints. Hits requester-pays S3 via `DuckDB`.
    pub fn fit(&self) -> Result<Value, ResearchError> {
        let con = duckdb::Connection::open_in_memory().map_err(ResearchError::DuckdbOpen)?;
        con.execute_batch(
            "INSTALL httpfs; LOAD httpfs; \
             CREATE SECRET (TYPE S3, PROVIDER CREDENTIAL_CHAIN); \
             SET s3_requester_pays=true;",
        )
        .map_err(ResearchError::DuckdbConfigure)?;
        let urls = self
            .dates()
            .iter()
            .map(|d| format!("{BASE}/date={d}/fills.parquet"))
            .collect::<Vec<String>>();
        let coins = COINS.map(|c| format!("'{c}'")).join(",");
        let sql = format!(
            "SELECT coin, count(*) AS fills, sum(price*size)::DOUBLE AS total \
             FROM read_parquet(['{}']) WHERE coin IN ({coins}) GROUP BY coin ORDER BY coin",
            urls.join("','")
        );
        let mut stmt = con.prepare(&sql).map_err(ResearchError::DuckdbQuery)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, f64>(2)?)))
            .map_err(ResearchError::DuckdbQuery)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(ResearchError::DuckdbQuery)?;
        let days = self.dates().len();
        let assets = rows
            .into_iter()
            .map(|(coin, fills, total)| {
                let v = json!({
                    "fills": fills,
                    "daily_notional_usd": ((total / 2.0) / days.real()).round_to(2),
                    "vpin_bucket_usd": Self::bucket_usd(total, days).round_to(2),
                });
                (coin, v)
            })
            .collect::<serde_json::Map<String, Value>>();
        let first = self.dates().first().copied().unwrap_or("");
        let last = self.dates().last().copied().unwrap_or("");
        Ok(json!({
            "dex": DEX,
            "span": format!("{first}..{last}"),
            "days": days,
            "assets": assets,
            "note": "one-sided volume (fills double-count both counterparties → /2); V = daily/50 (ELO).",
        }))
    }

    const fn dates(&self) -> &'a [&'a str] {
        self.dates
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_usd_halves_and_divides_by_fifty() {
        // 7 days, $700B both-sides ⇒ one-sided $350B ⇒ $50B/day ⇒ /50 = $1B bucket.
        assert!((Reservoir::bucket_usd(700e9, 7) - 1e9).abs() < 1e-3);
        // Halving is real: doubling the both-sides input doubles the bucket.
        assert!((Reservoir::bucket_usd(1400e9, 7) - 2e9).abs() < 1e-3);
    }
}
