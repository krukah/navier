//! The order-entry form widget: coin/side/price/size/tif/reduce-only, live-validated through the
//! instrument's tick/lot rules. Four-file split — `model` (data + predicates), `transitions`
//! (mutations), `validate` (build/validate), `render` (draw).

mod model;
mod render;
mod transitions;
mod validate;

pub(crate) use model::{FormSubmitResult, OrderFormState};
pub(crate) use render::render_order_form;
pub(crate) use transitions::{
    backspace, clear, clear_field, delete, input_char, move_left, move_right, next_field, previous_field, set_focused,
    set_response,
};
pub(crate) use validate::validate;
