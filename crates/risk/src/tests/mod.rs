//! Unit tests in a tree that mirrors the source modules: one file per source module, nested
//! `mod`s for grouped leaves. Tests reach only the crate's public/`pub(crate)` surface; a
//! test needing a module's leaf-private internals stays inline in that module instead.

mod fixture;
mod margin;
mod posture;
mod risk_gate;
