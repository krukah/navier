//! How hard a `QuoteIntent` wants its level chased (FRAMEWORK §3.1).

/// A hint, not a command: how aggressively the Allocator/OMS should pursue a quote's level.
/// Ordered least-to-most aggressive, so the Allocator can compare urgencies when resolving
/// same-level conflicts (FRAMEWORK §4.2). The mechanics live in the Allocator/OMS; a strategy
/// only states intent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Urgency {
    /// Rest patiently; do not chase if the level moves.
    Passive,
    /// The default posture for steady-state quoting.
    #[default]
    Normal,
    /// Chase the level / shed inventory promptly (e.g. a quiescing unwind).
    Urgent,
}
