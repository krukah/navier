//! Trading-screen mutations: panel focus, table selection, and the confirm-staging lifecycle. The
//! only place the screen state changes.

use super::model::{Pending, TradingState};
use super::panel::{Mode, Panel};
use crate::traits::Cyclic;
use crate::venue::RestingOrder;
use crate::widgets::order_form::{self, FormSubmitResult};
use base::Universe;

/// Focus the next panel (blurring/focusing the order form as it gains/loses focus).
pub(crate) fn next_panel(state: &mut TradingState) {
    state.panel = state.panel.next();
    sync_form_focus(state);
}

/// Focus the previous panel.
pub(crate) fn previous_panel(state: &mut TradingState) {
    state.panel = state.panel.prev();
    sync_form_focus(state);
}

fn sync_form_focus(state: &mut TradingState) {
    order_form::set_focused(&mut state.order_form, state.panel == Panel::Order);
}

/// Move the positions selection down, bounded by `count`.
pub(crate) fn positions_next(state: &mut TradingState, count: usize) {
    state.positions_sel = step_down(state.positions_sel, count);
}

/// Move the positions selection up.
pub(crate) fn positions_prev(state: &mut TradingState, count: usize) {
    state.positions_sel = step_up(state.positions_sel, count);
}

/// Move the resting selection down, bounded by `count`.
pub(crate) fn resting_next(state: &mut TradingState, count: usize) {
    state.resting_sel = step_down(state.resting_sel, count);
}

/// Move the resting selection up.
pub(crate) fn resting_prev(state: &mut TradingState, count: usize) {
    state.resting_sel = step_up(state.resting_sel, count);
}

fn step_down(sel: usize, count: usize) -> usize {
    if count == 0 {
        0
    } else {
        (sel + 1).min(count - 1)
    }
}

fn step_up(sel: usize, count: usize) -> usize {
    let _ = count;
    sel.saturating_sub(1)
}

/// Validate the order form and, if valid, stage a submit and enter confirm mode. Returns true when
/// staged; false leaves the form errors visible for the operator to fix.
pub(crate) fn stage_submit(state: &mut TradingState, universe: &Universe) -> bool {
    match order_form::validate(&mut state.order_form, universe) {
        Some(order) => {
            state.pending = Some(Pending::Submit(order));
            state.mode = Mode::Confirm;
            true
        }
        None => false,
    }
}

/// Stage a cancel of the currently-selected resting order and enter confirm mode.
pub(crate) fn stage_cancel(state: &mut TradingState, resting: &[RestingOrder]) {
    if let Some(order) = resting.get(state.resting_sel) {
        state.pending = Some(Pending::Cancel {
            coin: order.coin().to_string(),
            oid: order.oid(),
        });
        state.mode = Mode::Confirm;
    }
}

/// Abandon the staged action and return to edit mode.
pub(crate) fn cancel_confirm(state: &mut TradingState) {
    state.pending = None;
    state.mode = Mode::Edit;
}

/// Take the staged action for execution, returning to edit mode.
pub(crate) fn take_pending(state: &mut TradingState) -> Option<Pending> {
    state.mode = Mode::Edit;
    state.pending.take()
}

/// Record a submit outcome on the form and, on success, clear the price/size for the next order.
pub(crate) fn set_submit_result(state: &mut TradingState, result: FormSubmitResult) {
    if matches!(result, FormSubmitResult::Ack(_)) {
        order_form::clear(&mut state.order_form);
    }
    order_form::set_response(&mut state.order_form, result);
}
