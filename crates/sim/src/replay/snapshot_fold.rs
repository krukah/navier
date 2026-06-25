/// How a full L2 snapshot folds into the OFI accumulator.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SnapshotFold {
    /// Treat each snapshot as an `isSnapshot`/resync — reseed the OFI baseline (no flow). The
    /// live/recorded default: flow accrues from the BBO updates between snapshots.
    #[default]
    Reseed,
    /// Treat consecutive snapshots as book updates — diff them so multi-level OFI accumulates.
    /// For snapshot-stream sources with no separate BBO/diff feed (the historical `l2Book`
    /// archive, RESEARCH §1.5).
    Update,
}
