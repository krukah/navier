//! Unit tests in a tree that mirrors the source modules: one file per source group/module,
//! nested `mod`s for the leaves, plus shared fixtures. Tests reach the crate's
//! public/`pub(crate)` surface only, never a module's leaf-private items.

mod fixture;
mod journal;
mod ledger;
mod model;
mod reference_journal;
mod replay;
mod replay_parity;
mod report;
mod sim_venue;
