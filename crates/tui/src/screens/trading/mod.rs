//! The trading screen: order form + positions/resting tables, panel focus, and the confirm
//! lifecycle for live submit/cancel. Four-file split plus `panel` (focus/mode enums).

mod model;
mod panel;
mod render;
mod transitions;

pub(crate) use model::{Pending, TradingState};
pub(crate) use panel::{Mode, Panel};
pub(crate) use render::render_trading;
pub(crate) use transitions::{
    cancel_confirm, next_panel, positions_next, positions_prev, previous_panel, resting_next, resting_prev,
    set_submit_result, stage_cancel, stage_submit, take_pending,
};
