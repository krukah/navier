use base::AssetId;

/// Per-instrument attribution within a [`Report`](crate::Report).
#[derive(Clone, Debug)]
pub struct AssetReport {
    asset: AssetId,
    position: f64,
    max_abs_position: f64,
    realized: f64,
    fees: f64,
    funding: f64,
    fills: u64,
}

impl AssetReport {
    /// One instrument's attribution, in field order (see the accessors).
    pub fn new(
        asset: AssetId,
        position: f64,
        max_abs_position: f64,
        realized: f64,
        fees: f64,
        funding: f64,
        fills: u64,
    ) -> Self {
        Self {
            asset,
            position,
            max_abs_position,
            realized,
            fees,
            funding,
            fills,
        }
    }

    /// Instrument.
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// Final signed position (units).
    pub fn position(&self) -> f64 {
        self.position
    }

    /// Largest absolute position held (units).
    pub fn max_abs_position(&self) -> f64 {
        self.max_abs_position
    }

    /// Realized `PnL`.
    pub fn realized(&self) -> f64 {
        self.realized
    }

    /// Fees paid (signed; negative = net rebate).
    pub fn fees(&self) -> f64 {
        self.fees
    }

    /// Funding accrued (signed; positive = received).
    pub fn funding(&self) -> f64 {
        self.funding
    }

    /// Own fills.
    pub fn fills(&self) -> u64 {
        self.fills
    }
}
