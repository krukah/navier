use crate::{AssetId, Instrument, Notional};

impl Instrument {
    /// BTC-like: `szDecimals = 5` ⇒ at most 1 price decimal and 5 significant figures.
    pub(crate) fn btc() -> Self {
        Instrument::builder(AssetId::new(0), "BTC")
            .sz_decimals(5)
            .max_leverage(50)
            .build()
    }

    /// SOL-like: `szDecimals = 2` ⇒ at most 4 price decimals.
    pub(crate) fn sol() -> Self {
        Instrument::builder(AssetId::new(2), "SOL")
            .sz_decimals(2)
            .max_leverage(20)
            .build()
    }
}

impl Notional {
    /// A notional from a USD decimal string.
    pub(crate) fn usd(s: &str) -> Self {
        Notional::from_decimal(s).unwrap()
    }
}
