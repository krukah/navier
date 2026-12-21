//! The order-entry form widget: coin/side/price/size/tif/reduce-only, live-validated through the
//! instrument's tick/lot rules. Split into `model` (data + predicates, with its `transitions` and
//! `validate` children) and `render` (draw).

mod form_field;
mod form_submit_result;
mod model;
mod render;

pub(crate) use form_field::FormField;
pub(crate) use form_submit_result::FormSubmitResult;
pub(crate) use model::OrderFormState;
