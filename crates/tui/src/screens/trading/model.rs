//! Trading-screen state: the order form, focused panel, mode, table selections, and any staged
//! action awaiting confirmation. Pure data + predicates; mutations live in `transitions.rs`.

use super::panel::{Mode, Panel};
use crate::venue::OrderRequest;
use crate::widgets::order_form::OrderFormState;
use base::Universe;

/// A live action staged in [`Mode::Confirm`], executed by the app on Enter.
#[derive(Clone, Debug)]
pub(crate) enum Pending {
    /// Submit a validated order.
    Submit(OrderRequest),
    /// Cancel a resting order by `(coin, oid)`.
    Cancel { coin: String, oid: u64 },
}

impl Pending {
    /// A one-line human summary shown in the confirm dialog.
    pub(crate) fn summary(&self) -> String {
        match self {
            Self::Submit(o) => format!(
                "{} {} {} @ {} [{}]{}",
                if o.is_buy() { "BUY" } else { "SELL" },
                o.sz().as_f64(),
                o.instrument().coin(),
                o.px().as_f64(),
                o.tif().label(),
                if o.reduce_only() { " reduce-only" } else { "" },
            ),
            Self::Cancel { coin, oid } => format!("CANCEL {coin} #{oid}"),
        }
    }
}

/// The full trading-screen state.
#[derive(Clone, Debug)]
pub(crate) struct TradingState {
    pub(super) order_form: OrderFormState,
    pub(super) panel: Panel,
    pub(super) mode: Mode,
    pub(super) positions_sel: usize,
    pub(super) resting_sel: usize,
    pub(super) pending: Option<Pending>,
}

impl TradingState {
    /// Build the screen for a universe, focusing the order form.
    pub(crate) fn new(universe: &Universe) -> Self {
        let mut order_form = OrderFormState::new(universe);
        crate::widgets::order_form::set_focused(&mut order_form, true);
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
