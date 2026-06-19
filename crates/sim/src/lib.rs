//! `sim` — the event-driven simulator.
//!
//! Replays recorded (or synthetic) data through the **same** `signal` /
//! `strategy` / `risk` / `oms` code paths used live, via an
//! in-memory `venue` implementation and a virtual `Clock`. Models fills, fees
//! (maker rebate/taker), funding accrual on the oracle price, and latency. Hosts the
//! replay-parity test harness — the first-class artifact that makes every backtest
//! trustworthy (ADR-0003).
//!
//! Phase-2: the in-memory replay venue — [`JournalSource`] replays a recorded journal as a
//! `MarketDataSource`, driving a [`VirtualClock`] from the recorded monotonic stream so the
//! engine sees the exact tick boundaries it saw live (RESEARCH §2–3). The fill model, fees,
//! funding accrual, latency, and the replay-parity harness land next. See `docs/RESEARCH.md`.

mod journal_source;
mod virtual_clock;

pub use journal_source::JournalSource;
pub use virtual_clock::VirtualClock;
