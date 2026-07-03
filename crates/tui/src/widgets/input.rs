//! A single-line text input: value + cursor + focus, plus an inline validity marker the form sets
//! so an invalid field can be highlighted. Pure state; the form's transitions drive it.

/// Editable text field state.
#[derive(Clone, Debug, Default)]
pub(crate) struct InputState {
    value: String,
    cursor: usize,
    placeholder: String,
    invalid: Option<String>,
}

impl InputState {
    /// A fresh empty field with the given placeholder.
    pub(crate) fn new(placeholder: impl Into<String>) -> Self {
        Self {
            placeholder: placeholder.into(),
            ..Self::default()
        }
    }

    /// The current text.
    pub(crate) fn value(&self) -> &str {
        &self.value
    }

    /// Cursor byte offset (fields are ASCII: digits, `.`, `-`).
    pub(crate) fn cursor(&self) -> usize {
        self.cursor
    }

    /// The placeholder shown when empty.
    pub(crate) fn placeholder(&self) -> &str {
        &self.placeholder
    }

    /// The inline validation error, if the field is currently marked invalid.
    pub(crate) fn invalid(&self) -> Option<&str> {
        self.invalid.as_deref()
    }

    /// Whether the field is empty.
    pub(crate) fn is_empty(&self) -> bool {
        self.value.is_empty()
    }

    /// Insert a character at the cursor.
    pub(crate) fn insert(&mut self, c: char) {
        self.value.insert(self.cursor, c);
        self.cursor += c.len_utf8();
    }

    /// Delete the character before the cursor.
    pub(crate) fn backspace(&mut self) {
        if self.cursor > 0 {
            let prev = self.value[..self.cursor]
                .chars()
                .next_back()
                .map(char::len_utf8)
                .unwrap_or(0);
            self.cursor -= prev;
            self.value.remove(self.cursor);
        }
    }

    /// Delete the character at the cursor.
    pub(crate) fn delete(&mut self) {
        if self.cursor < self.value.len() {
            self.value.remove(self.cursor);
        }
    }

    /// Clear the field and its validity marker.
    pub(crate) fn clear(&mut self) {
        self.value.clear();
        self.cursor = 0;
        self.invalid = None;
    }

    /// Move the cursor one character left.
    pub(crate) fn move_left(&mut self) {
        if self.cursor > 0 {
            let prev = self.value[..self.cursor]
                .chars()
                .next_back()
                .map(char::len_utf8)
                .unwrap_or(0);
            self.cursor -= prev;
        }
    }

    /// Move the cursor one character right.
    pub(crate) fn move_right(&mut self) {
        if self.cursor < self.value.len() {
            let next = self.value[self.cursor..]
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(0);
            self.cursor += next;
        }
    }

    /// Mark the field valid (clear any error).
    pub(crate) fn set_valid(&mut self) {
        self.invalid = None;
    }

    /// Mark the field invalid with a short reason.
    pub(crate) fn set_invalid(&mut self, reason: impl Into<String>) {
        self.invalid = Some(reason.into());
    }
}
