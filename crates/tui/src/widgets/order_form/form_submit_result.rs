//! The outcome of a submit attempt.

/// The outcome of a submit attempt, shown under the form until the next edit.
#[derive(Clone, Debug)]
pub(crate) enum FormSubmitResult {
    /// The venue accepted the order; carries the raw response line.
    Ack(String),
    /// The order was rejected (validation or venue); carries the reason.
    Error(String),
}
