use serde::Deserialize;

/// The `marginSummary` object of `clearinghouseState`.
#[derive(Deserialize)]
pub(crate) struct RawMargin {
    #[serde(rename = "accountValue")]
    pub(crate) account_value: String,
    #[serde(rename = "totalMarginUsed", default)]
    pub(crate) total_margin_used: String,
    #[serde(rename = "totalNtlPos", default)]
    pub(crate) total_ntl_pos: String,
}
