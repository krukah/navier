//! Replay-parity gate over the committed reference session (RESEARCH §4, CONVENTIONS §6).
//!
//! Runs the `Replay` harness over the same `research/fixtures/reference.journal` the Python
//! reader decodes, and asserts the signal-substrate trajectory reproduces the values pinned
//! in `reference.expected.json` — the very object `research/test_parity.py` checks. So the
//! live Rust signal paths (`book` + `signal`, via `sim`'s replay) and the Python research view
//! agree on one set of bytes, and the determinism gate guarantees a replay never drifts.

use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use sim::{JournalSource, Replay};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../research/fixtures")
        .canonicalize()
        .expect("research/fixtures exists")
}

fn approx(got: f64, want: f64) {
    assert!((got - want).abs() <= 1e-9, "expected {want}, got {got}");
}

#[test]
fn harness_trajectory_matches_the_cross_language_contract() {
    let journal = fs::read(fixtures().join("reference.journal")).unwrap();
    let expected: Value =
        serde_json::from_slice(&fs::read(fixtures().join("reference.expected.json")).unwrap())
            .unwrap();

    let mut source = JournalSource::open(journal.as_slice()).unwrap();
    let rows = Replay::new().run(&mut source);
    assert_eq!(rows.len() as u64, expected["frames"].as_u64().unwrap());

    // The first row is the seed snapshot: its closed-form fair value is the parity contract.
    let first = &rows[0];
    let fs_exp = &expected["first_snapshot"];
    approx(
        first.best_bid.unwrap().as_f64(),
        fs_exp["best_bid_px"].as_f64().unwrap(),
    );
    approx(
        first.best_ask.unwrap().as_f64(),
        fs_exp["best_ask_px"].as_f64().unwrap(),
    );
    approx(
        first.imbalance.unwrap(),
        fs_exp["imbalance"].as_f64().unwrap(),
    );
    approx(
        first.microprice.unwrap(),
        fs_exp["microprice"].as_f64().unwrap(),
    );
    approx(
        first.depth_imbalance.unwrap(),
        fs_exp["depth_imbalance_l5_rho0_5"].as_f64().unwrap(),
    );

    // The funding context is carried by the trajectory once the asset-ctx event replays.
    let ctx_exp = &expected["asset_ctx"];
    let last = rows.last().unwrap();
    approx(
        last.oracle.unwrap().as_f64(),
        ctx_exp["oracle"].as_f64().unwrap(),
    );
    approx(
        last.mark.unwrap().as_f64(),
        ctx_exp["mark"].as_f64().unwrap(),
    );
}

#[test]
fn replay_of_the_reference_session_is_deterministic() {
    let journal = fs::read(fixtures().join("reference.journal")).unwrap();
    let run = || Replay::new().run(&mut JournalSource::open(journal.as_slice()).unwrap());
    let (a, b) = (run(), run());
    assert!(
        a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.parity_eq(y, 0.0)),
        "two replays of the reference session diverged — a parity regression"
    );
}
