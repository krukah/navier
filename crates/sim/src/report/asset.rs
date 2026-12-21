use base::AssetId;

/// Per-instrument attribution within a [`Report`](crate::Report).
#[derive(Clone, Debug)]
pub struct AssetReport {
    /// Instrument.
    pub asset: AssetId,
    /// Final signed position (units).
    pub position: f64,
    /// Largest absolute position held (units).
    pub max_abs_position: f64,
    /// Realized `PnL`.
    pub realized: f64,
    /// Fees paid (signed; negative = net rebate).
    pub fees: f64,
    /// Funding accrued (signed; positive = received).
    pub funding: f64,
    /// Own fills.
    pub fills: u64,
}
