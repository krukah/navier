//! One `(key, label)` choice of a select.

/// One choice in a [`SelectState`](crate::widgets::select::SelectState).
#[derive(Clone, Debug)]
pub(crate) struct SelectOption {
    key: String,
    label: String,
}

impl SelectOption {
    /// Build an option from its stable key and display label.
    pub(crate) fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
        }
    }

    pub(crate) fn key(&self) -> &str {
        &self.key
    }

    pub(crate) fn label(&self) -> &str {
        &self.label
    }
}
