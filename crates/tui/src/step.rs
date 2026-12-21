//! What the sync input handler asks the async loop to do next.

/// What the sync input handler asks the (async) loop to do after handling a key.
pub(crate) enum Step {
    /// Nothing further.
    None,
    /// Re-pull venue reads.
    Refresh,
    /// Execute the staged confirm action, then refresh.
    Execute,
}
