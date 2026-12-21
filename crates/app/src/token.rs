use std::fmt;

/// A word the operator supplied — a CLI argument or a configured coin — quoted back in an error.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Token(String);

impl From<&str> for Token {
    fn from(word: &str) -> Self {
        Self(word.to_owned())
    }
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.0)
    }
}
