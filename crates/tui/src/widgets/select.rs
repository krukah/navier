//! A cycling single-choice select: an ordered set of `(key, label)` options with a focused cursor.
//! `key` is the stable value the form reads; `label` is what the operator sees.

use crate::widgets::select_option::SelectOption;

/// Cycling select state: never empty by construction, so there is always a current option.
#[derive(Clone, Debug)]
pub(crate) struct SelectState {
    options: Vec<SelectOption>,
    index: usize,
}

impl SelectState {
    /// Build from a non-empty option list; panics on empty (a programming error at construction).
    pub(crate) fn new(options: Vec<SelectOption>) -> Self {
        assert!(!options.is_empty(), "SelectState needs at least one option");
        Self { options, index: 0 }
    }

    /// The current option's stable key.
    pub(crate) fn value(&self) -> &str {
        self.options()[self.index()].key()
    }

    /// The current option's display label.
    pub(crate) fn label(&self) -> &str {
        self.options()[self.index()].label()
    }

    /// Advance to the next option, wrapping.
    pub(crate) fn next(&mut self) {
        *self.index_mut() = (self.index() + 1) % self.options().len();
    }

    /// Step to the previous option, wrapping.
    pub(crate) fn previous(&mut self) {
        *self.index_mut() = (self.index() + self.options().len() - 1) % self.options().len();
    }

    const fn index(&self) -> usize {
        self.index
    }

    fn index_mut(&mut self) -> &mut usize {
        &mut self.index
    }

    const fn options(&self) -> &[SelectOption] {
        self.options.as_slice()
    }
}
