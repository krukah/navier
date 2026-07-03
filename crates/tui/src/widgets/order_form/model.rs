//! Order-form data model: fields, focus, and pure derived predicates. No mutation, no I/O — the
//! single source of truth for what the form *is*. Mutations live in `transitions.rs`, validation in
//! `validate.rs`, drawing in `render.rs`.

use crate::widgets::input::InputState;
use crate::widgets::select::{SelectOption, SelectState};
use base::Universe;

/// The outcome of a submit attempt, shown under the form until the next edit.
#[derive(Clone, Debug)]
pub(crate) enum FormSubmitResult {
    /// The venue accepted the order; carries the raw response line.
    Ack(String),
    /// The order was rejected (validation or venue); carries the reason.
    Error(String),
}

/// Which field currently holds the cursor. Order defines the tab sequence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FormField {
    /// The instrument (select over the universe).
    #[default]
    Coin,
    /// Buy or sell (select).
    Side,
    /// Limit price (text).
    Price,
    /// Order size (text).
    Size,
    /// Time-in-force (select).
    Tif,
    /// Reduce-only toggle (select).
    ReduceOnly,
}

impl FormField {
    /// The next field in tab order, wrapping.
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Coin => Self::Side,
            Self::Side => Self::Price,
            Self::Price => Self::Size,
            Self::Size => Self::Tif,
            Self::Tif => Self::ReduceOnly,
            Self::ReduceOnly => Self::Coin,
        }
    }

    /// The previous field in tab order, wrapping.
    pub(crate) fn previous(self) -> Self {
        match self {
            Self::Coin => Self::ReduceOnly,
            Self::Side => Self::Coin,
            Self::Price => Self::Side,
            Self::Size => Self::Price,
            Self::Tif => Self::Size,
            Self::ReduceOnly => Self::Tif,
        }
    }
}

/// The complete order-form state.
#[derive(Clone, Debug)]
pub(crate) struct OrderFormState {
    pub(super) focused_field: FormField,
    pub(super) focused: bool,
    pub(super) coin: SelectState,
    pub(super) side: SelectState,
    pub(super) price: InputState,
    pub(super) size: InputState,
    pub(super) tif: SelectState,
    pub(super) reduce_only: SelectState,
    pub(super) errors: Vec<String>,
    pub(super) response: Option<FormSubmitResult>,
}

impl OrderFormState {
    /// Build a form whose coin selector is seeded from `universe`.
    pub(crate) fn new(universe: &Universe) -> Self {
        let coins: Vec<SelectOption> = universe
            .instruments()
            .iter()
            .map(|i| SelectOption::new(i.coin(), i.coin()))
            .collect();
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
            reduce_only: SelectState::new(vec![
                SelectOption::new("NO", "no"),
                SelectOption::new("YES", "reduce-only"),
            ]),
            errors: Vec::new(),
            response: None,
        }
    }

    /// The focused field.
    pub(crate) fn focused_field(&self) -> FormField {
        self.focused_field
    }

    /// Whether the form as a whole holds focus.
    pub(crate) fn focused(&self) -> bool {
        self.focused
    }

    /// The coin selector.
    pub(crate) fn coin(&self) -> &SelectState {
        &self.coin
    }

    /// The side selector.
    pub(crate) fn side(&self) -> &SelectState {
        &self.side
    }

    /// The price input.
    pub(crate) fn price(&self) -> &InputState {
        &self.price
    }

    /// The size input.
    pub(crate) fn size(&self) -> &InputState {
        &self.size
    }

    /// The time-in-force selector.
    pub(crate) fn tif(&self) -> &SelectState {
        &self.tif
    }

    /// The reduce-only selector.
    pub(crate) fn reduce_only(&self) -> &SelectState {
        &self.reduce_only
    }

    /// Accumulated validation errors from the last submit attempt.
    pub(crate) fn errors(&self) -> &[String] {
        &self.errors
    }

    /// The last submit outcome, if any.
    pub(crate) fn response(&self) -> Option<&FormSubmitResult> {
        self.response.as_ref()
    }

    /// Whether the cursor is on the last field (Enter here submits).
    pub(crate) fn is_on_last_field(&self) -> bool {
        self.focused_field == FormField::ReduceOnly
    }
}
