//! Time-in-force for a manual order.

/// Time-in-force for a manual order. Mirrors the venue's three modes without naming any exchange:
/// `Alo` posts (maker/post-only), `Ioc` takes (immediate-or-cancel), `Gtc` rests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderTif {
    /// Add-liquidity-only: post-only maker order, rejected if it would cross.
    Alo,
    /// Immediate-or-cancel: take whatever is available now, cancel the rest.
    Ioc,
    /// Good-till-cancelled: rest until filled or cancelled.
    Gtc,
}

impl OrderTif {
    /// Short label for display (`ALO`/`IOC`/`GTC`).
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Alo => "ALO",
            Self::Ioc => "IOC",
            Self::Gtc => "GTC",
        }
    }
}
