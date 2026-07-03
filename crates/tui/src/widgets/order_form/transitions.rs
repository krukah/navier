//! Order-form mutations: one function per operator intent, each `&mut OrderFormState`. The only
//! place the form's state changes.

use super::model::{FormField, FormSubmitResult, OrderFormState};

/// Move focus to the next field.
pub(crate) fn next_field(state: &mut OrderFormState) {
    state.focused_field = state.focused_field.next();
}

/// Move focus to the previous field.
pub(crate) fn previous_field(state: &mut OrderFormState) {
    state.focused_field = state.focused_field.previous();
}

/// Focus or blur the whole form.
pub(crate) fn set_focused(state: &mut OrderFormState, focused: bool) {
    state.focused = focused;
}

/// Handle a character: digits/`.`/`-` edit a text field; on a select it cycles forward.
pub(crate) fn input_char(state: &mut OrderFormState, c: char) {
    match state.focused_field {
        FormField::Price | FormField::Size if is_numeric_char(c) => {
            let field = if state.focused_field == FormField::Price {
                &mut state.price
            } else {
                &mut state.size
            };
            field.insert(c);
        }
        FormField::Price | FormField::Size => {}
        FormField::Coin => state.coin.next(),
        FormField::Side => state.side.next(),
        FormField::Tif => state.tif.next(),
        FormField::ReduceOnly => state.reduce_only.next(),
    }
}

fn is_numeric_char(c: char) -> bool {
    c.is_ascii_digit() || c == '.' || c == '-'
}

/// Backspace in the focused text field.
pub(crate) fn backspace(state: &mut OrderFormState) {
    if let Some(field) = text_field(state) {
        field.backspace();
    }
}

/// Delete-forward in the focused text field.
pub(crate) fn delete(state: &mut OrderFormState) {
    if let Some(field) = text_field(state) {
        field.delete();
    }
}

/// Clear the focused text field entirely.
pub(crate) fn clear_field(state: &mut OrderFormState) {
    if let Some(field) = text_field(state) {
        field.clear();
    }
}

/// Left arrow: move the cursor in a text field, or select the previous option.
pub(crate) fn move_left(state: &mut OrderFormState) {
    match state.focused_field {
        FormField::Price => state.price.move_left(),
        FormField::Size => state.size.move_left(),
        FormField::Coin => state.coin.previous(),
        FormField::Side => state.side.previous(),
        FormField::Tif => state.tif.previous(),
        FormField::ReduceOnly => state.reduce_only.previous(),
    }
}

/// Right arrow: move the cursor in a text field, or select the next option.
pub(crate) fn move_right(state: &mut OrderFormState) {
    match state.focused_field {
        FormField::Price => state.price.move_right(),
        FormField::Size => state.size.move_right(),
        FormField::Coin => state.coin.next(),
        FormField::Side => state.side.next(),
        FormField::Tif => state.tif.next(),
        FormField::ReduceOnly => state.reduce_only.next(),
    }
}

/// Reset the form to a clean slate (after a successful submit), keeping selections.
pub(crate) fn clear(state: &mut OrderFormState) {
    state.price.clear();
    state.size.clear();
    state.errors.clear();
}

/// Record the outcome of a submit attempt, shown beneath the form.
pub(crate) fn set_response(state: &mut OrderFormState, result: FormSubmitResult) {
    state.response = Some(result);
}

/// The focused text field, or `None` when a select is focused.
fn text_field(state: &mut OrderFormState) -> Option<&mut crate::widgets::input::InputState> {
    match state.focused_field {
        FormField::Price => Some(&mut state.price),
        FormField::Size => Some(&mut state.size),
        _ => None,
    }
}
