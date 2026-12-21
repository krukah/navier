//! The `Venue` seam: the async port the cockpit programs against. `app` provides the
//! hyperliquid-backed impl (the only place naming the exchange); tests and offline runs use
//! [`MockVenue`]. The UI is generic over `dyn Venue` and never names a concrete client.
//! The DTOs are normalized, in `base` vocabulary; the UI never sees a raw exchange payload.

mod account_snapshot;
mod mock;
mod order_request;
mod order_tif;
mod position;
mod resting_order;
mod seam;

pub use account_snapshot::AccountSnapshot;
pub use mock::MockVenue;
pub use order_request::OrderRequest;
pub use order_tif::OrderTif;
pub use position::Position;
pub use resting_order::RestingOrder;
pub use seam::Venue;
