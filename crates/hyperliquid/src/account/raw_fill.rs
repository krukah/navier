use serde::Deserialize;

/// One `userFills` element — only the fields we total. REST stays tolerant (no
/// `deny_unknown_fields`): a new venue fill field must not blank the whole P&L poll.
#[derive(Deserialize)]
pub(crate) struct RawFill {
    px: String,
    sz: String,
    fee: String,
    #[serde(rename = "closedPnl", default)]
    closed_pnl: String,
}

impl RawFill {
    /// Traded notional `px·sz`, `0` for an unparseable field.
    pub(crate) fn notional(&self) -> f64 {
        self.px.parse().unwrap_or(0.0) * self.sz.parse().unwrap_or(0.0)
    }

    /// The fee, `0` when unparseable.
    pub(crate) fn fee(&self) -> f64 {
        self.fee.parse().unwrap_or(0.0)
    }

    /// The realized `PnL`, `0` when unparseable or absent.
    pub(crate) fn closed_pnl(&self) -> f64 {
        self.closed_pnl.parse().unwrap_or(0.0)
    }
}
