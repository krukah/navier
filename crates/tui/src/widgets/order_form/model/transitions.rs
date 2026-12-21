//! Order-form mutations: one method per operator intent. The only place the form's state changes.

use crate::widgets::input::InputState;
use crate::widgets::order_form::{FormField, FormSubmitResult, OrderFormState};

impl OrderFormState {
    /// Move focus to the next field.
    pub(crate) fn next_field(&mut self) {
        *self.focused_field_mut() = self.focused_field().next();
    }

    /// Move focus to the previous field.
    pub(crate) fn previous_field(&mut self) {
        *self.focused_field_mut() = self.focused_field().previous();
    }

    /// Focus or blur the whole form.
    pub(crate) fn set_focused(&mut self, focused: bool) {
        *self.focused_mut() = focused;
    }

    /// Handle a character: digits/`.`/`-` edit a text field; on a select it cycles forward.
    pub(crate) fn input_char(&mut self, c: char) {
        match self.focused_field() {
            FormField::Price | FormField::Size if Self::is_numeric_char(c) => {
                let field = if self.focused_field() == FormField::Price {
                    self.price_mut()
                } else {
                    self.size_mut()
                };
                field.insert(c);
            }
            FormField::Price | FormField::Size => {}
            FormField::Coin => self.coin_mut().next(),
            FormField::Side => self.side_mut().next(),
            FormField::Tif => self.tif_mut().next(),
            FormField::ReduceOnly => self.reduce_only_mut().next(),
        }
    }

    fn is_numeric_char(c: char) -> bool {
        c.is_ascii_digit() || c == '.' || c == '-'
    }

    /// Backspace in the focused text field.
    pub(crate) fn backspace(&mut self) {
        if let Some(field) = self.text_field() {
            field.backspace();
        }
    }

    /// Delete-forward in the focused text field.
    pub(crate) fn delete(&mut self) {
        if let Some(field) = self.text_field() {
            field.delete();
        }
    }

    /// Clear the focused text field entirely.
    pub(crate) fn clear_field(&mut self) {
        if let Some(field) = self.text_field() {
            field.clear();
        }
    }

    /// Left arrow: move the cursor in a text field, or select the previous option.
    pub(crate) fn move_left(&mut self) {
        match self.focused_field() {
            FormField::Price => self.price_mut().move_left(),
            FormField::Size => self.size_mut().move_left(),
            FormField::Coin => self.coin_mut().previous(),
            FormField::Side => self.side_mut().previous(),
            FormField::Tif => self.tif_mut().previous(),
            FormField::ReduceOnly => self.reduce_only_mut().previous(),
        }
    }

    /// Right arrow: move the cursor in a text field, or select the next option.
    pub(crate) fn move_right(&mut self) {
        match self.focused_field() {
            FormField::Price => self.price_mut().move_right(),
            FormField::Size => self.size_mut().move_right(),
            FormField::Coin => self.coin_mut().next(),
            FormField::Side => self.side_mut().next(),
            FormField::Tif => self.tif_mut().next(),
            FormField::ReduceOnly => self.reduce_only_mut().next(),
        }
    }

    /// Reset the form to a clean slate (after a successful submit), keeping selections.
    pub(crate) fn clear(&mut self) {
        self.price_mut().clear();
        self.size_mut().clear();
        self.errors_mut().clear();
    }

    /// Record the outcome of a submit attempt, shown beneath the form.
    pub(crate) fn set_response(&mut self, result: FormSubmitResult) {
        *self.response_mut() = Some(result);
    }

    /// The focused text field, or `None` when a select is focused.
    fn text_field(&mut self) -> Option<&mut InputState> {
        match self.focused_field() {
            FormField::Price => Some(self.price_mut()),
            FormField::Size => Some(self.size_mut()),
            _ => None,
        }
    }
}
