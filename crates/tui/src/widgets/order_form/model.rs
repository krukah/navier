//! Order-form data model: fields, focus, and pure derived predicates. No I/O — the single source
//! of truth for what the form *is*. Mutations live in the child `transitions`, validation in the
//! child `validate` (children so they reach the private fields), drawing in `render.rs`.

mod transitions;
mod validate;

#[cfg(test)]
mod tests;

use base::Universe;

use crate::widgets::input::InputState;
use crate::widgets::order_form::{FormField, FormSubmitResult};
use crate::widgets::select::SelectState;
use crate::widgets::select_option::SelectOption;

/// The complete order-form state.
#[derive(Clone, Debug)]
pub(crate) struct OrderFormState {
    focused_field: FormField,
    focused: bool,
    coin: SelectState,
    side: SelectState,
    price: InputState,
    size: InputState,
    tif: SelectState,
    reduce_only: SelectState,
    errors: Vec<String>,
    response: Option<FormSubmitResult>,
}

impl OrderFormState {
    /// Build a form whose coin selector is seeded from `universe`.
    pub(crate) fn new(universe: &Universe) -> Self {
        let coins = universe
            .instruments()
            .iter()
            .map(|i| SelectOption::new(i.coin(), i.coin()))
            .collect::<Vec<SelectOption>>();
        Self {
            focused_field: FormField::default(),
            focused: false,
            coin: SelectState::new(coins),
            side: SelectState::new(vec![
                SelectOption::new("BUY", "BUY (bid)"),
                SelectOption::new("SELL", "SELL (ask)"),
            ]),
            price: InputState::new("limit price"),
            size: InputState::new("size"),
            tif: SelectState::new(vec![
                SelectOption::new("IOC", "IOC (taker)"),
                SelectOption::new("ALO", "ALO (maker/post-only)"),
                SelectOption::new("GTC", "GTC (rest)"),
            ]),
            reduce_only: SelectState::new(vec![SelectOption::new("NO", "no"), SelectOption::new("YES", "reduce-only")]),
            errors: Vec::new(),
            response: None,
        }
    }

    /// The focused field.
    pub(crate) fn focused_field(&self) -> FormField {
        self.focused_field
    }

    fn focused_field_mut(&mut self) -> &mut FormField {
        &mut self.focused_field
    }

    /// Whether the form as a whole holds focus.
    pub(crate) fn focused(&self) -> bool {
        self.focused
    }

    fn focused_mut(&mut self) -> &mut bool {
        &mut self.focused
    }

    /// The coin selector.
    pub(crate) fn coin(&self) -> &SelectState {
        &self.coin
    }

    fn coin_mut(&mut self) -> &mut SelectState {
        &mut self.coin
    }

    /// The side selector.
    pub(crate) fn side(&self) -> &SelectState {
        &self.side
    }

    fn side_mut(&mut self) -> &mut SelectState {
        &mut self.side
    }

    /// The price input.
    pub(crate) fn price(&self) -> &InputState {
        &self.price
    }

    fn price_mut(&mut self) -> &mut InputState {
        &mut self.price
    }

    /// The size input.
    pub(crate) fn size(&self) -> &InputState {
        &self.size
    }

    fn size_mut(&mut self) -> &mut InputState {
        &mut self.size
    }

    /// The time-in-force selector.
    pub(crate) fn tif(&self) -> &SelectState {
        &self.tif
    }

    fn tif_mut(&mut self) -> &mut SelectState {
        &mut self.tif
    }

    /// The reduce-only selector.
    pub(crate) fn reduce_only(&self) -> &SelectState {
        &self.reduce_only
    }

    fn reduce_only_mut(&mut self) -> &mut SelectState {
        &mut self.reduce_only
    }

    /// Accumulated validation errors from the last submit attempt.
    pub(crate) fn errors(&self) -> &[String] {
        &self.errors
    }

    fn errors_mut(&mut self) -> &mut Vec<String> {
        &mut self.errors
    }

    /// The last submit outcome, if any.
    pub(crate) fn response(&self) -> Option<&FormSubmitResult> {
        self.response.as_ref()
    }

    fn response_mut(&mut self) -> &mut Option<FormSubmitResult> {
        &mut self.response
    }

    /// Whether the cursor is on the last field (Enter here submits).
    pub(crate) fn is_on_last_field(&self) -> bool {
        self.focused_field() == FormField::ReduceOnly
    }
}
