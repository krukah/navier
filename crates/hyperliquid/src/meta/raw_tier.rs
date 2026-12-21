use serde::Deserialize;

/// One `marginTiers` element: the notional lower bound and the leverage cap above it.
#[derive(Deserialize)]
pub(crate) struct RawTier {
    #[serde(rename = "lowerBound")]
    lower_bound: String,
    #[serde(rename = "maxLeverage")]
    max_leverage: u8,
}

impl RawTier {
    pub(crate) fn lower_bound(&self) -> &str {
        &self.lower_bound
    }

    pub(crate) fn max_leverage(&self) -> u8 {
        self.max_leverage
    }
}
