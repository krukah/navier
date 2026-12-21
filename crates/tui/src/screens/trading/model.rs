//! Trading-screen state: the order form, focused panel, mode, table selections, and any staged
//! action awaiting confirmation, with the panel-focus, selection, and confirm-staging mutations.

use base::Universe;

use crate::screens::trading::{Mode, Panel, Pending};
use crate::traits::Cyclic;
use crate::venue::RestingOrder;
use crate::widgets::order_form::{FormSubmitResult, OrderFormState};

/// The full trading-screen state.
#[derive(Clone, Debug)]
pub(crate) struct TradingState {
    order_form: OrderFormState,
    panel: Panel,
    mode: Mode,
    positions_sel: usize,
    resting_sel: usize,
    pending: Option<Pending>,
}

impl TradingState {
    /// Build the screen for a universe, focusing the order form.
    pub(crate) fn new(universe: &Universe) -> Self {
        let mut order_form = OrderFormState::new(universe);
        order_form.set_focused(true);
        Self {
            order_form,
            panel: Panel::Order,
            mode: Mode::Edit,
            positions_sel: 0,
            resting_sel: 0,
            pending: None,
        }
    }

    /// The order form.
    pub(crate) fn order_form(&self) -> &OrderFormState {
        &self.order_form
    }

    /// The order form, mutably — for the app's input routing.
    pub(crate) fn order_form_mut(&mut self) -> &mut OrderFormState {
        &mut self.order_form
    }

    /// The focused panel.
    pub(crate) fn panel(&self) -> Panel {
        self.panel
    }

    /// The current mode.
    pub(crate) fn mode(&self) -> Mode {
        self.mode
    }

    /// The selected positions-table row.
    pub(crate) fn positions_sel(&self) -> usize {
        self.positions_sel
    }

    /// The selected resting-table row.
    pub(crate) fn resting_sel(&self) -> usize {
        self.resting_sel
    }

    /// The staged action awaiting confirmation, if any.
    pub(crate) fn pending(&self) -> Option<&Pending> {
        self.pending.as_ref()
    }
}

impl TradingState {
    /// Focus the next panel (blurring/focusing the order form as it gains/loses focus).
    pub(crate) fn next_panel(&mut self) {
        self.panel = self.panel.next();
        self.sync_form_focus();
    }

    /// Focus the previous panel.
    pub(crate) fn previous_panel(&mut self) {
        self.panel = self.panel.prev();
        self.sync_form_focus();
    }

    fn sync_form_focus(&mut self) {
        self.order_form.set_focused(self.panel == Panel::Order);
    }

    /// Move the positions selection down, bounded by `count`.
    pub(crate) fn positions_next(&mut self, count: usize) {
        self.positions_sel = Self::step_down(self.positions_sel, count);
    }

    /// Move the positions selection up.
    pub(crate) fn positions_prev(&mut self) {
        self.positions_sel = Self::step_up(self.positions_sel);
    }

    /// Move the resting selection down, bounded by `count`.
    pub(crate) fn resting_next(&mut self, count: usize) {
        self.resting_sel = Self::step_down(self.resting_sel, count);
    }

    /// Move the resting selection up.
    pub(crate) fn resting_prev(&mut self) {
        self.resting_sel = Self::step_up(self.resting_sel);
    }

    fn step_down(sel: usize, count: usize) -> usize {
        if count == 0 { 0 } else { (sel + 1).min(count - 1) }
    }

    fn step_up(sel: usize) -> usize {
        sel.saturating_sub(1)
    }

    /// Validate the order form and, if valid, stage a submit and enter confirm mode. Returns true when
    /// staged; false leaves the form errors visible for the operator to fix.
    pub(crate) fn stage_submit(&mut self, universe: &Universe) -> bool {
        match self.order_form.validate(universe) {
            Some(order) => {
                self.pending = Some(Pending::Submit(order));
                self.mode = Mode::Confirm;
                true
            }
            None => false,
        }
    }

    /// Stage a cancel of the currently-selected resting order and enter confirm mode.
    pub(crate) fn stage_cancel(&mut self, resting: &[RestingOrder]) {
        if let Some(order) = resting.get(self.resting_sel) {
            self.pending = Some(Pending::Cancel {
                coin: order.coin().to_string(),
                oid: order.oid(),
            });
            self.mode = Mode::Confirm;
        }
    }

    /// Abandon the staged action and return to edit mode.
    pub(crate) fn cancel_confirm(&mut self) {
        self.pending = None;
        self.mode = Mode::Edit;
    }

    /// Take the staged action for execution, returning to edit mode.
    pub(crate) fn take_pending(&mut self) -> Option<Pending> {
        self.mode = Mode::Edit;
        self.pending.take()
    }

    /// Record a submit outcome on the form and, on success, clear the price/size for the next order.
    pub(crate) fn set_submit_result(&mut self, result: FormSubmitResult) {
        if matches!(result, FormSubmitResult::Ack(_)) {
            self.order_form.clear();
        }
        self.order_form.set_response(result);
    }
}
