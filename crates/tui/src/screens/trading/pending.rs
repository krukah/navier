//! A live action staged for confirmation.

use crate::venue::OrderRequest;

/// A live action staged in [`Mode::Confirm`](crate::screens::trading::Mode::Confirm), executed by the app on Enter.
#[derive(Clone, Debug)]
pub(crate) enum Pending {
    /// Submit a validated order.
    Submit(OrderRequest),
    /// Cancel a resting order by `(coin, oid)`.
    Cancel { coin: String, oid: u64 },
}

impl Pending {
    /// A one-line human summary shown in the confirm dialog.
    pub(crate) fn summary(&self) -> String {
        match self {
            Self::Submit(o) => format!(
                "{} {} {} @ {} [{}]{}",
                if o.is_buy() { "BUY" } else { "SELL" },
                o.sz().as_f64(),
                o.instrument().coin(),
                o.px().as_f64(),
                o.tif().label(),
                if o.reduce_only() { " reduce-only" } else { "" },
            ),
            Self::Cancel { coin, oid } => format!("CANCEL {coin} #{oid}"),
        }
    }
}
