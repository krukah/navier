use base::{AssetId, MonoInstant};
use venue::MarketEvent;

/// The replay ordering key every event carries: its instrument and monotonic receive time.
pub(crate) trait Stamped {
    /// The event's instrument and monotonic ordering key.
    fn key(&self) -> (AssetId, MonoInstant);

    /// The engine receive time (the replay ordering key alone).
    fn t_mono(&self) -> MonoInstant {
        self.key().1
    }
}

impl Stamped for MarketEvent {
    fn key(&self) -> (AssetId, MonoInstant) {
        match self {
            MarketEvent::L2Snapshot { asset, t_mono, .. }
            | MarketEvent::Bbo { asset, t_mono, .. }
            | MarketEvent::FundingCtx { asset, t_mono, .. }
            | MarketEvent::OwnOrderUpdate { asset, t_mono, .. }
            | MarketEvent::OwnFill { asset, t_mono, .. } => (*asset, *t_mono),
            MarketEvent::Trade { trade, t_mono } => (trade.asset(), *t_mono),
        }
    }
}
