//! The per-stream column builders of the lake transcode: partition + clock columns every row
//! carries, plus each stream's own, assembled into a polars frame.

use base::{AssetId, SCALE_DECIMALS, Side};
use polars::prelude::*;

use crate::ResearchError;
use crate::data::Record;
use crate::num::Real;

/// The base partition + clock columns every row carries.
pub(crate) struct Rows {
    asset: Vec<String>,
    dt: Vec<String>,
    mono: Vec<u64>,
    wall: Vec<u64>,
    venue: Vec<Option<u64>>,
}

impl Rows {
    fn new() -> Self {
        Self {
            asset: vec![],
            dt: vec![],
            mono: vec![],
            wall: vec![],
            venue: vec![],
        }
    }

    /// The partition value for an asset: the configured symbol, else the raw index.
    fn asset_name(asset: AssetId, symbols: &[String]) -> String {
        let i = asset.index() as usize;
        symbols.get(i).cloned().unwrap_or_else(|| i.to_string())
    }

    /// `"bid"`/`"ask"` — the side label the Python rows used.
    fn side_str(side: Side) -> &'static str {
        match side {
            Side::Bid => "bid",
            Side::Ask => "ask",
        }
    }

    /// UTC `YYYY-MM-DD` from a wall-clock millisecond stamp (Hinnant's civil-from-days; no
    /// calendar dep). Matches `datetime.fromtimestamp(wall/1000, tz=utc).strftime("%Y-%m-%d")`.
    pub(crate) fn dt_utc(wall_ms: u64) -> String {
        // u64::MAX / 86_400_000 fits in i64, so the day count converts exactly.
        let days = (wall_ms / 86_400_000).cast_signed() + 719_468;
        let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
        let doe = days - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = era * 400 + yoe + i64::from(m <= 2);
        format!("{y:04}-{m:02}-{d:02}")
    }

    fn push(&mut self, asset: AssetId, symbols: &[String], r: &Record) {
        let s = match r {
            Record::Trade(t) => t.stamps(),
            Record::Bbo(b) => b.stamps(),
            Record::Snapshot(x) => x.stamps(),
            Record::Ctx(c) => c.stamps(),
        };
        self.asset_mut().push(Self::asset_name(asset, symbols));
        self.dt_mut().push(Self::dt_utc(s.wall().millis()));
        self.mono_mut().push(s.mono().nanos());
        self.wall_mut().push(s.wall().millis());
        self.venue_mut().push(s.venue().map(base::WallMs::millis));
    }

    /// Build a frame from the base columns plus the stream's own, or `None` if no rows.
    fn frame(self, mut cols: Vec<Column>) -> Result<Option<DataFrame>, ResearchError> {
        if self.asset().is_empty() {
            return Ok(None);
        }
        let mut all = vec![
            Column::new("asset".into(), self.asset()),
            Column::new("dt".into(), self.dt()),
            Column::new("mono".into(), self.mono()),
            Column::new("wall".into(), self.wall()),
            Column::new("venue".into(), self.venue()),
        ];
        all.append(&mut cols);
        Ok(Some(DataFrame::new(all)?))
    }

    pub(crate) fn trades(records: &[Record], symbols: &[String]) -> Result<Option<DataFrame>, ResearchError> {
        let mut rows = Self::new();
        let (mut side, mut px, mut sz) = (Vec::new(), Vec::new(), Vec::new());
        for r in records {
            if let Record::Trade(t) = r {
                rows.push(t.asset(), symbols, r);
                side.push(Self::side_str(t.side()));
                px.push(t.exec().price().as_f64());
                sz.push(t.exec().qty().as_f64());
            }
        }
        rows.frame(vec![
            Column::new("side".into(), side),
            Column::new("px".into(), px),
            Column::new("sz".into(), sz),
        ])
    }

    pub(crate) fn bbo(records: &[Record], symbols: &[String]) -> Result<Option<DataFrame>, ResearchError> {
        let mut rows = Self::new();
        let (mut bid_px, mut bid_sz, mut ask_px, mut ask_sz) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for r in records {
            if let Record::Bbo(b) = r {
                rows.push(b.asset(), symbols, r);
                bid_px.push(b.bid().map(|l| l.price().as_f64()));
                bid_sz.push(b.bid().map(|l| l.qty().as_f64()));
                ask_px.push(b.ask().map(|l| l.price().as_f64()));
                ask_sz.push(b.ask().map(|l| l.qty().as_f64()));
            }
        }
        rows.frame(vec![
            Column::new("bid_px".into(), bid_px),
            Column::new("bid_sz".into(), bid_sz),
            Column::new("ask_px".into(), ask_px),
            Column::new("ask_sz".into(), ask_sz),
        ])
    }

    pub(crate) fn asset_ctx(records: &[Record], symbols: &[String]) -> Result<Option<DataFrame>, ResearchError> {
        let scale = 10f64.powi(SCALE_DECIMALS.cast_signed());
        let mut rows = Self::new();
        let (mut oracle, mut mark, mut funding) = (Vec::new(), Vec::new(), Vec::new());
        for r in records {
            if let Record::Ctx(c) = r {
                rows.push(c.asset(), symbols, r);
                oracle.push(c.oracle().as_f64());
                mark.push(c.mark().as_f64());
                funding.push(c.funding().real() / scale);
            }
        }
        rows.frame(vec![
            Column::new("oracle".into(), oracle),
            Column::new("mark".into(), mark),
            Column::new("funding".into(), funding),
        ])
    }

    pub(crate) fn l2(records: &[Record], symbols: &[String]) -> Result<Option<DataFrame>, ResearchError> {
        let mut rows = Self::new();
        let (mut side, mut level, mut px, mut sz) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for r in records {
            if let Record::Snapshot(s) = r {
                for (label, levels) in [("bid", s.bids()), ("ask", s.asks())] {
                    for (l, rank) in levels.iter().zip(0u32..) {
                        rows.push(s.asset(), symbols, r);
                        side.push(label);
                        level.push(rank);
                        px.push(l.price().as_f64());
                        sz.push(l.qty().as_f64());
                    }
                }
            }
        }
        rows.frame(vec![
            Column::new("side".into(), side),
            Column::new("level".into(), level),
            Column::new("px".into(), px),
            Column::new("sz".into(), sz),
        ])
    }

    const fn asset(&self) -> &[String] {
        self.asset.as_slice()
    }

    fn asset_mut(&mut self) -> &mut Vec<String> {
        &mut self.asset
    }

    const fn dt(&self) -> &[String] {
        self.dt.as_slice()
    }

    fn dt_mut(&mut self) -> &mut Vec<String> {
        &mut self.dt
    }

    const fn mono(&self) -> &[u64] {
        self.mono.as_slice()
    }

    fn mono_mut(&mut self) -> &mut Vec<u64> {
        &mut self.mono
    }

    const fn venue(&self) -> &[Option<u64>] {
        self.venue.as_slice()
    }

    fn venue_mut(&mut self) -> &mut Vec<Option<u64>> {
        &mut self.venue
    }

    const fn wall(&self) -> &[u64] {
        self.wall.as_slice()
    }

    fn wall_mut(&mut self) -> &mut Vec<u64> {
        &mut self.wall
    }
}
