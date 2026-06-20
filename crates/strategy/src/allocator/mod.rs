//! Composition: the [`Allocator`]/[`Portfolio`] deterministic fold that merges same-side
//! intents, nets opposing (the self-trade defense) under a [`ConflictPolicy`]/[`SumMerge`]
//! policy, and sizes within a [`Budget`] into one `base::TargetBook` per instrument.

mod budget;
mod conflict_policy;
mod fold;
mod portfolio;
mod sum_merge;

pub use budget::*;
pub use conflict_policy::*;
pub use fold::*;
pub use portfolio::*;
pub use sum_merge::*;
