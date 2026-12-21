//! The trading screen: order form + positions/resting tables, panel focus, and the confirm
//! lifecycle for live submit/cancel. `model` holds the state and its mutations, `render`
//! draws it.

mod mode;
mod model;
mod panel;
mod pending;
mod render;

pub(crate) use mode::Mode;
pub(crate) use model::TradingState;
pub(crate) use panel::Panel;
pub(crate) use pending::Pending;
