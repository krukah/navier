//! Journal format + reconstruction parity gate (Gate 1 #3, RESEARCH §4.3).
//!
//! Decodes a committed reference journal, reconstructs its book in `book`, and checks the
//! closed-form best-level microprice (`P_wmid`, SIGNALS §2.2) plus structural invariants
//! against committed expected values. The fixture is byte-reproducible from this code and the
//! expected values recomputed from it, so the on-disk format cannot drift silently — this is
//! the byte-level anchor the Rust research layer (the `research` crate) relies on rather than
//! a second decoder.
//!
//! The fixture is regenerated from this code (never hand-edited) after an intentional
//! format or content change:
//!
//! ```sh
//! REGEN_FIXTURE=1 cargo test -p sim --test reference_journal
//! ```

use std::fs;
use std::path::PathBuf;

use base::*;
use book::Book;
use record::*;
use serde_json::{Value, json};

/// `research/fixtures/`, relative to this crate's manifest — the one place both this gate and
/// the `research` crate's tests read the committed fixture from.
fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../research/fixtures")
        .canonicalize()
        .expect("research/fixtures exists")
}

fn journal_path() -> PathBuf {
    fixtures_dir().join("reference.journal")
}

fn expected_path() -> PathBuf {
    fixtures_dir().join("reference.expected.json")
}

fn lvl(px: i64, sz: i64) -> Level {
    Level::new(Price::from_mantissa(px), Qty::from_mantissa(sz))
}

/// Three deterministic clocks per event, derived from `mono` so the fixture is stable.
fn stamps(mono: u64) -> Stamps {
    let base = 1_700_000_000_000;
    Stamps::new(
        MonoInstant::new(mono),
        WallMs::new(base + mono - 1_000),
        Some(WallMs::new(base + mono - 1_001)),
    )
}

/// The canonical reference session: one L2 snapshot, a trade through the touch, a BBO
/// tightening, and a funding/asset-ctx tick — one of every market-data frame kind. Built
/// once, here, so the committed bytes are reproducible and drift-checked.
fn canonical_journal() -> Vec<u8> {
    let mut buf = Vec::new();
    let mut w = JournalWriter::create(
        &mut buf,
        SegmentHeader::new(MonoInstant::new(1_000), WallMs::new(1_700_000_000_000)),
    )
    .unwrap();

    let snapshot = L2SnapshotRecord::new(
        stamps(1_001),
        AssetId::new(0),
        vec![
            lvl(10_000_000_000, 300_000_000),
            lvl(9_950_000_000, 500_000_000),
            lvl(9_900_000_000, 800_000_000),
        ],
        vec![
            lvl(10_050_000_000, 200_000_000),
            lvl(10_100_000_000, 400_000_000),
            lvl(10_150_000_000, 600_000_000),
        ],
    );
    w.append(
        kind::L2_SNAPSHOT,
        L2SnapshotRecord::SCHEMA_VERSION,
        &snapshot.encode(),
    )
    .unwrap();

    let trade = TradeRecord::new(
        stamps(1_002),
        AssetId::new(0),
        Side::Ask,
        Exec::new(
            Price::from_mantissa(10_050_000_000),
            Qty::from_mantissa(100_000_000),
        ),
    );
    w.append(kind::TRADE, TradeRecord::SCHEMA_VERSION, &trade.encode())
        .unwrap();

    let bbo = BboRecord::new(
        stamps(1_003),
        AssetId::new(0),
        Some(lvl(10_000_000_000, 200_000_000)),
        Some(lvl(10_050_000_000, 100_000_000)),
    );
    w.append(kind::BBO, BboRecord::SCHEMA_VERSION, &bbo.encode())
        .unwrap();

    let ctx = AssetCtxRecord::new(
        stamps(1_004),
        AssetId::new(0),
        Price::from_mantissa(10_025_000_000),
        Price::from_mantissa(10_030_000_000),
        1_250,
    );
    w.append(
        kind::ASSET_CTX,
        AssetCtxRecord::SCHEMA_VERSION,
        &ctx.encode(),
    )
    .unwrap();

    w.flush().unwrap();
    buf
}

/// What a faithful reader must reproduce from the fixture: frame counts, the first
/// snapshot's reconstructed touch + microprice + depth-imbalance, and the asset-ctx values.
fn expected(bytes: &[u8]) -> Value {
    let mut counts = (0u32, 0u32, 0u32, 0u32); // l2, bbo, trade, asset_ctx
    let mut book = Book::new();
    let mut first_snapshot: Option<Value> = None;
    let mut last_ctx: Option<Value> = None;

    let (_, mut reader) = JournalReader::open(bytes).unwrap();
    while let Some(frame) = reader.next_frame().unwrap() {
        match frame.tag() {
            kind::L2_SNAPSHOT => {
                let snap = L2SnapshotRecord::decode(frame.payload()).unwrap();
                counts.0 += 1;
                if first_snapshot.is_none() {
                    book.apply_snapshot(snap.bids(), snap.asks());
                    let (bid, ask) = (book.best_bid().unwrap(), book.best_ask().unwrap());
                    let depth_imbalance =
                        signal::DepthImbalance::new(5, signal::ExpDecay::new(0.5));
                    first_snapshot = Some(json!({
                        "best_bid_px": bid.price().as_f64(),
                        "best_bid_qty": bid.qty().as_f64(),
                        "best_ask_px": ask.price().as_f64(),
                        "best_ask_qty": ask.qty().as_f64(),
                        "imbalance": book.imbalance().unwrap(),
                        "microprice": book.weighted_mid().unwrap(),
                        "depth_imbalance_l5_rho0_5": depth_imbalance.of(&book).unwrap(),
                    }));
                }
            }
            kind::BBO => counts.1 += 1,
            kind::TRADE => counts.2 += 1,
            kind::ASSET_CTX => {
                let ctx = AssetCtxRecord::decode(frame.payload()).unwrap();
                counts.3 += 1;
                last_ctx = Some(json!({
                    "oracle": ctx.oracle().as_f64(),
                    "mark": ctx.mark().as_f64(),
                    "funding_per_hr": ctx.funding() as f64 / 1e8,
                }));
            }
            _ => {}
        }
    }

    json!({
        "frames": counts.0 + counts.1 + counts.2 + counts.3,
        "counts": {
            "l2_snapshot": counts.0,
            "bbo": counts.1,
            "trade": counts.2,
            "asset_ctx": counts.3,
        },
        "first_snapshot": first_snapshot.unwrap(),
        "asset_ctx": last_ctx.unwrap(),
    })
}

fn approx(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9, "expected {b}, got {a}");
}

#[test]
fn reference_journal_reconstructs_and_matches_the_parity_contract() {
    let canonical = canonical_journal();
    let want = expected(&canonical);

    if std::env::var_os("REGEN_FIXTURE").is_some() {
        fs::write(journal_path(), &canonical).unwrap();
        fs::write(
            expected_path(),
            format!("{}\n", serde_json::to_string_pretty(&want).unwrap()),
        )
        .unwrap();
    }

    // The committed fixture is byte-identical to what this code produces — so it is
    // reproducible and cannot rot silently against the format.
    let on_disk = fs::read(journal_path()).unwrap();
    assert_eq!(
        on_disk, canonical,
        "committed journal drifted; rerun with REGEN_FIXTURE=1"
    );

    // The committed expected values match a fresh reconstruction.
    let committed: Value = serde_json::from_slice(&fs::read(expected_path()).unwrap()).unwrap();
    assert_eq!(
        committed, want,
        "committed expected.json drifted; rerun with REGEN_FIXTURE=1"
    );

    // Reconstruct from the on-disk bytes and assert the structural invariants a reader
    // must hold: a clean, sorted, uncrossed book whose microprice sits inside the touch.
    let (_, mut reader) = JournalReader::open(on_disk.as_slice()).unwrap();
    let mut book = Book::new();
    let mut microprice = None;
    while let Some(frame) = reader.next_frame().unwrap() {
        match frame.tag() {
            kind::L2_SNAPSHOT => {
                let snap = L2SnapshotRecord::decode(frame.payload()).unwrap();
                book.apply_snapshot(snap.bids(), snap.asks());
                microprice.get_or_insert(book.weighted_mid().unwrap());
            }
            kind::BBO => {
                let bbo = BboRecord::decode(frame.payload()).unwrap();
                book.apply_bbo(bbo.bid(), bbo.ask());
            }
            _ => {}
        }
    }

    assert!(!book.is_crossed());
    assert!(book.bids().windows(2).all(|w| w[0].price() > w[1].price()));
    assert!(book.asks().windows(2).all(|w| w[0].price() < w[1].price()));
    let (bid, ask) = (book.best_bid().unwrap(), book.best_ask().unwrap());
    let micro = microprice.unwrap();
    assert!(bid.price().as_f64() <= micro && micro <= ask.price().as_f64());

    // The microprice the gate pins is the first snapshot's reconstructed weighted mid.
    approx(
        micro,
        committed["first_snapshot"]["microprice"].as_f64().unwrap(),
    );
}
