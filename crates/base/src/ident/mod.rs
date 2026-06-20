//! Opaque identifier newtypes: client [`Cloid`], venue [`Oid`], strategy [`StrategyId`].

mod cloid;
mod oid;
mod strategy_id;

pub use cloid::*;
pub use oid::*;
pub use strategy_id::*;
