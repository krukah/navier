//! Unit tests in a tree that mirrors the source modules: one file per source group/module,
//! nested `mod`s for the leaves. Tests reach the crate's public/`pub(crate)` surface only —
//! never a module's leaf-private items — so the standalone layout costs no visibility.

mod fixture;
mod funding;
mod signals;
mod snapshot;
mod stats;
mod substrate;
