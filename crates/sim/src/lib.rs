//! `sim` — the event-driven simulator.
//!
//! Replays recorded (or synthetic) data through the **same** `signal` /
//! `strategy` / `risk` / `oms` code paths used live, via an
//! in-memory `venue` implementation and a virtual `Clock`. Models fills, fees
//! (maker rebate/taker), funding accrual on the oracle price, and latency. Hosts the
//! replay-parity test harness — the first-class artifact that makes every backtest
//! trustworthy (ADR-0003).
//!
//! Phase-2: the in-memory replay venue and the fill/cost model.
//!
//! [`JournalSource`] replays a recorded journal as a `MarketDataSource`, driving a
//! [`VirtualClock`] from the recorded monotonic stream so the engine sees the exact tick
//! boundaries it saw live (RESEARCH §2–3). The cost model (RESEARCH §3.1) is deliberately
//! conservative: [`MakerFill`] is a FIFO-back maker queue driven by recorded flow (so adverse
//! selection is reproduced, not assumed), [`Fees`] applies signed maker/taker rates,
//! [`Funding`] accrues hourly on the oracle price, and [`Latency`] injects action/feed delays.
//! Magnitudes (fee rates, latency offsets) and the empirical latency distributions are
//! injected/calibration; the maker-fee **sign** is TODO-VERIFY (RESEARCH §3.1).
//!
//! [`Replay`] is the parity harness: it drives a recorded session through the **same**
//! `book`/`signal` paths the live engine uses and emits a [`FeatureRow`] trajectory, the
//! artifact two runs (or live vs sim) must agree on bit-for-bit / within `ε_sig` (RESEARCH §4).
//! See `docs/RESEARCH.md`.

mod feature_row;
mod fee_model;
mod fees;
mod fill_model;
mod funding;
mod immediate_fill;
mod journal_source;
mod latency;
mod latency_model;
mod ledger;
mod maker_fill;
mod replay;
mod report;
mod sim_venue;
mod virtual_clock;

pub use feature_row::FeatureRow;
pub use fee_model::FeeModel;
pub use fees::Fees;
pub use fill_model::FillModel;
pub use funding::Funding;
pub use immediate_fill::ImmediateFill;
pub use journal_source::JournalSource;
pub use latency::Latency;
pub use latency_model::LatencyModel;
pub use ledger::Ledger;
pub use maker_fill::MakerFill;
pub use replay::{Replay, SnapshotFold};
pub use report::{AssetReport, Report};
pub use sim_venue::{FillKind, SimVenue};
pub use virtual_clock::VirtualClock;
