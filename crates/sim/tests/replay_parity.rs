//! Replay-parity gate over the committed reference session: the `Replay` harness over
//! `research/fixtures/reference.journal` must reproduce the trajectory values pinned in
//! `reference.expected.json` (the object `reference_journal.rs` and the `research` crate read),
//! and two replays must never drift from each other.

use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use sim::{JournalSource, Replay};

/// The committed reference fixtures and their comparison tolerance.
struct Fixture;

impl Fixture {
    fn dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../research/fixtures")
            .canonicalize()
            .expect("research/fixtures exists")
    }

    fn approx(got: f64, want: f64) {
        assert!((got - want).abs() <= 1e-9, "expected {want}, got {got}");
    }
}

#[test]
fn harness_trajectory_matches_the_cross_language_contract() {
    let journal = fs::read(Fixture::dir().join("reference.journal")).unwrap();
    let expected: Value =
        serde_json::from_slice(&fs::read(Fixture::dir().join("reference.expected.json")).unwrap()).unwrap();

    let mut source = JournalSource::open(journal.as_slice()).unwrap();
    let rows = Replay::new().run(&mut source);
    assert_eq!(rows.len() as u64, expected["frames"].as_u64().unwrap());

    // The first row is the seed snapshot: its closed-form fair value is the parity contract.
    let first = &rows[0];
    let fs_exp = &expected["first_snapshot"];
    Fixture::approx(first.best_bid().unwrap().as_f64(), fs_exp["best_bid_px"].as_f64().unwrap());
    Fixture::approx(first.best_ask().unwrap().as_f64(), fs_exp["best_ask_px"].as_f64().unwrap());
    Fixture::approx(first.imbalance().unwrap(), fs_exp["imbalance"].as_f64().unwrap());
    Fixture::approx(first.microprice().unwrap(), fs_exp["microprice"].as_f64().unwrap());
    Fixture::approx(first.depth_imbalance().unwrap(), fs_exp["depth_imbalance_l5_rho0_5"].as_f64().unwrap());

    // The funding context is carried by the trajectory once the asset-ctx event replays.
    let ctx_exp = &expected["asset_ctx"];
    let last = rows.last().unwrap();
    Fixture::approx(last.oracle().unwrap().as_f64(), ctx_exp["oracle"].as_f64().unwrap());
    Fixture::approx(last.mark().unwrap().as_f64(), ctx_exp["mark"].as_f64().unwrap());
}

#[test]
fn replay_of_the_reference_session_is_deterministic() {
    let journal = fs::read(Fixture::dir().join("reference.journal")).unwrap();
    let run = || Replay::new().run(&mut JournalSource::open(journal.as_slice()).unwrap());
    let (a, b) = (run(), run());
    assert!(
        a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.parity_eq(y, 0.0)),
        "two replays of the reference session diverged — a parity regression"
    );
}
