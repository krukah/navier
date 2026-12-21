use serde::Deserialize;

/// Per-position leverage object (`{type: "cross"|"isolated", value: n}`).
#[derive(Deserialize, Default)]
pub(crate) struct RawLeverage {
    #[serde(default)]
    pub(crate) value: f64,
}
