//! `strategy` — the [`Strategy`] trait and its composition. Strategies are pure functions of
//! `(Snapshot, inventory view, params)` emitting [`QuoteIntent`]s, never orders, and cannot reach
//! the venue, OMS, risk, or each other; composition happens once, in the [`Allocator`], into one
//! `base::TargetBook` per instrument. Depends only on `base` and `signal`.

mod allocator;
mod framework;
mod inventory;
mod inventory_view;
mod mm;

#[cfg(test)]
mod tests;

pub use allocator::*;
pub use framework::*;
pub use inventory::*;
pub use inventory_view::*;
pub use mm::*;
