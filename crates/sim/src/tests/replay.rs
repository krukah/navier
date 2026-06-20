mod feature_row {
    use base::{AssetId, MonoInstant, Pxx};

    use crate::FeatureRow;

    fn row() -> FeatureRow {
        FeatureRow {
            t_mono: MonoInstant::new(1),
            asset: AssetId::new(0),
            best_bid: Some(Pxx::from_mantissa(100)),
            best_ask: Some(Pxx::from_mantissa(101)),
            mid: Some(100.5),
            spread: Some(1.0),
            imbalance: Some(0.6),
            microprice: Some(100.3),
            depth_imbalance: Some(0.58),
            cvd: 4.0,
            ofi: -1.0,
            vpin: Some(0.4),
            sigma: [Some(1.2), None, None],
            oracle: Some(Pxx::from_mantissa(100)),
            mark: Some(Pxx::from_mantissa(101)),
        }
    }

    #[test]
    fn identical_rows_are_parity_equal_exactly() {
        assert!(row().parity_eq(&row(), 0.0));
    }

    #[test]
    fn float_drift_within_epsilon_passes_but_fixed_point_must_match() {
        let mut drifted = row();
        drifted.microprice = Some(100.3 + 1e-10);
        assert!(row().parity_eq(&drifted, 1e-9)); // within ε_sig
        assert!(!row().parity_eq(&drifted, 0.0)); // not bit-exact

        let mut moved = row();
        moved.best_bid = Some(Pxx::from_mantissa(99)); // a fixed-point field differs
        assert!(!row().parity_eq(&moved, 1.0)); // no tolerance for fixed-point
    }
}

mod harness {
    use base::{AssetId, Exec, Level, MonoInstant, Pxx, Qty, Side, WallMs};
    use record::{
        AssetCtxRecord, BboRecord, JournalWriter, L2SnapshotRecord, SegmentHeader, Stamps,
        TradeRecord, kind,
    };

    use crate::{FeatureRow, JournalSource, Replay, SnapshotFold};

    fn lvl(px: i64, sz: i64) -> Level {
        Level::new(Pxx::from_mantissa(px), Qty::from_mantissa(sz))
    }

    fn stamps(mono: u64) -> Stamps {
        Stamps::new(MonoInstant::new(mono), WallMs::new(mono), None)
    }

    fn journal() -> Vec<u8> {
        let mut buf = Vec::new();
        let mut w = JournalWriter::create(
            &mut buf,
            SegmentHeader::new(MonoInstant::new(1_000), WallMs::new(0)),
        )
        .unwrap();
        let snap = L2SnapshotRecord::new(
            stamps(1_001),
            AssetId::new(0),
            vec![lvl(10_000_000_000, 300_000_000)],
            vec![lvl(10_050_000_000, 200_000_000)],
        );
        w.append(kind::L2_SNAPSHOT, 1, &snap.encode()).unwrap();
        let trade = TradeRecord::new(
            stamps(1_002),
            AssetId::new(0),
            Side::Bid,
            Exec::new(
                Pxx::from_mantissa(10_050_000_000),
                Qty::from_mantissa(150_000_000),
            ),
        );
        w.append(kind::TRADE, 1, &trade.encode()).unwrap();
        let bbo = BboRecord::new(
            stamps(1_003),
            AssetId::new(0),
            Some(lvl(10_010_000_000, 100_000_000)),
            Some(lvl(10_050_000_000, 100_000_000)),
        );
        w.append(kind::BBO, 1, &bbo.encode()).unwrap();
        let ctx = AssetCtxRecord::new(
            stamps(1_004),
            AssetId::new(0),
            Pxx::from_mantissa(10_025_000_000),
            Pxx::from_mantissa(10_030_000_000),
            1_250,
        );
        w.append(kind::ASSET_CTX, 1, &ctx.encode()).unwrap();
        w.flush().unwrap();
        buf
    }

    fn replay(buf: &[u8]) -> Vec<FeatureRow> {
        let mut source = JournalSource::open(buf).unwrap();
        Replay::new().run(&mut source)
    }

    #[test]
    fn replay_is_deterministic_bit_for_bit() {
        let buf = journal();
        let a = replay(&buf);
        let b = replay(&buf);
        assert_eq!(a.len(), 4);
        assert!(
            a.iter().zip(&b).all(|(x, y)| x.parity_eq(y, 0.0)),
            "two replays of one session diverged — a parity bug"
        );
    }

    #[test]
    fn update_fold_diffs_consecutive_snapshots_while_reseed_reads_no_flow() {
        // Two full snapshots; the best bid grows 3.0 → 8.0 at the same price (+5.0 of flow).
        let mut buf = Vec::new();
        let mut w = JournalWriter::create(
            &mut buf,
            SegmentHeader::new(MonoInstant::new(1_000), WallMs::new(0)),
        )
        .unwrap();
        for (t, bid_sz) in [(1_001, 300_000_000), (1_002, 800_000_000)] {
            let snap = L2SnapshotRecord::new(
                stamps(t),
                AssetId::new(0),
                vec![lvl(10_000_000_000, bid_sz)],
                vec![lvl(10_050_000_000, 200_000_000)],
            );
            w.append(kind::L2_SNAPSHOT, 1, &snap.encode()).unwrap();
        }
        w.flush().unwrap();
        // Update mode diffs the snapshots: the 2nd row carries +5.0 of OFI flow.
        let mut src = JournalSource::open(buf.as_slice()).unwrap();
        let update = Replay::new()
            .fold_snapshots(SnapshotFold::Update)
            .run(&mut src);
        assert!((update[1].ofi - 5.0).abs() <= 1e-9);
        // Reseed mode (the default) treats each snapshot as a baseline ⇒ no accumulated flow.
        let reseed = replay(&buf);
        assert_eq!(reseed[1].ofi, 0.0);
    }

    #[test]
    fn trajectory_tracks_the_substrate_through_the_session() {
        let rows = replay(&journal());
        // Snapshot seeds the book: imbalance 3/(3+2), microprice 0.6·100.5 + 0.4·100.0.
        assert!((rows[0].imbalance.unwrap() - 0.6).abs() <= 1e-9);
        assert!((rows[0].microprice.unwrap() - 100.3).abs() <= 1e-9);
        assert_eq!(rows[0].cvd, 0.0);
        // I^(L) over the single-level snapshot reduces to best-level I (0.6).
        assert!((rows[0].depth_imbalance.unwrap() - 0.6).abs() <= 1e-9);
        // A buy-aggressor trade of 1.5 lifts CVD.
        assert!((rows[1].cvd - 1.5).abs() <= 1e-9);
        // Funding context arrives on the last event.
        assert_eq!(rows[3].oracle, Some(Pxx::from_mantissa(10_025_000_000)));
        assert_eq!(rows[3].mark, Some(Pxx::from_mantissa(10_030_000_000)));
    }
}

mod journal_source {
    use base::{AssetId, Clock, Exec, Level, MonoInstant, Pxx, Qty, Side, WallMs};
    use book::Book;
    use record::{
        AssetCtxRecord, BboRecord, JournalWriter, L2SnapshotRecord, SegmentHeader, Stamps,
        TradeRecord, kind,
    };
    use venue::{MarketDataSource, MarketEvent};

    use crate::JournalSource;

    fn lvl(px: i64, sz: i64) -> Level {
        Level::new(Pxx::from_mantissa(px), Qty::from_mantissa(sz))
    }

    fn stamps(mono: u64) -> Stamps {
        Stamps::new(
            MonoInstant::new(mono),
            WallMs::new(1_700_000_000_000 + mono),
            None,
        )
    }

    /// A small recorded session: snapshot, a control frame (skipped on replay), trade, BBO,
    /// asset-ctx — anchored at mono 1_000.
    fn journal() -> Vec<u8> {
        let mut buf = Vec::new();
        let mut w = JournalWriter::create(
            &mut buf,
            SegmentHeader::new(MonoInstant::new(1_000), WallMs::new(0)),
        )
        .unwrap();
        let snap = L2SnapshotRecord::new(
            stamps(1_001),
            AssetId::new(0),
            vec![lvl(10_000_000_000, 300_000_000)],
            vec![lvl(10_050_000_000, 200_000_000)],
        );
        w.append(kind::L2_SNAPSHOT, 1, &snap.encode()).unwrap();
        w.append(kind::CONTROL, 1, b"skipme").unwrap(); // not market data → skipped
        let trade = TradeRecord::new(
            stamps(1_002),
            AssetId::new(0),
            Side::Ask,
            Exec::new(
                Pxx::from_mantissa(10_050_000_000),
                Qty::from_mantissa(100_000_000),
            ),
        );
        w.append(kind::TRADE, 1, &trade.encode()).unwrap();
        let bbo = BboRecord::new(
            stamps(1_003),
            AssetId::new(0),
            Some(lvl(10_010_000_000, 100_000_000)),
            Some(lvl(10_050_000_000, 100_000_000)),
        );
        w.append(kind::BBO, 1, &bbo.encode()).unwrap();
        let ctx = AssetCtxRecord::new(
            stamps(1_004),
            AssetId::new(0),
            Pxx::from_mantissa(10_025_000_000),
            Pxx::from_mantissa(10_030_000_000),
            1_250,
        );
        w.append(kind::ASSET_CTX, 1, &ctx.encode()).unwrap();
        w.flush().unwrap();
        buf
    }

    #[test]
    fn replays_market_events_and_skips_non_market_frames() {
        let buf = journal();
        let mut source = JournalSource::open(buf.as_slice()).unwrap();
        let kinds: Vec<_> = std::iter::from_fn(|| source.poll())
            .map(|e| match e {
                MarketEvent::L2Snapshot { .. } => "snap",
                MarketEvent::Bbo { .. } => "bbo",
                MarketEvent::Trade { .. } => "trade",
                MarketEvent::FundingCtx { .. } => "ctx",
                _ => "other",
            })
            .collect();
        // The control frame is absent; the four market-data frames replay in recorded order.
        assert_eq!(kinds, ["snap", "trade", "bbo", "ctx"]);
    }

    #[test]
    fn virtual_clock_advances_to_each_events_recorded_time() {
        let buf = journal();
        let mut source = JournalSource::open(buf.as_slice()).unwrap();
        let clock = source.clock();
        assert_eq!(clock.now(), MonoInstant::new(1_000)); // seeded at the anchor
        source.poll();
        assert_eq!(clock.now(), MonoInstant::new(1_001)); // snapshot
        source.poll();
        assert_eq!(clock.now(), MonoInstant::new(1_002)); // trade (control was skipped)
        while source.poll().is_some() {}
        assert_eq!(clock.now(), MonoInstant::new(1_004)); // last event; stays put at end
    }

    #[test]
    fn replayed_snapshot_reconstructs_the_book() {
        let buf = journal();
        let mut source = JournalSource::open(buf.as_slice()).unwrap();
        let mut book = Book::new();
        while let Some(event) = source.poll() {
            if let MarketEvent::L2Snapshot { bids, asks, .. } = event {
                book.apply_snapshot(&bids, &asks);
            }
        }
        assert_eq!(book.best_bid(), Some(lvl(10_000_000_000, 300_000_000)));
        assert_eq!(book.best_ask(), Some(lvl(10_050_000_000, 200_000_000)));
    }
}

mod virtual_clock {
    use base::{Clock, MonoInstant};

    use crate::VirtualClock;

    #[test]
    fn clones_share_one_instant_and_never_regress() {
        let clock = VirtualClock::new(MonoInstant::new(1_000));
        let view = clock.clone();
        assert_eq!(view.now(), MonoInstant::new(1_000));
        clock.set(MonoInstant::new(1_500));
        assert_eq!(view.now(), MonoInstant::new(1_500)); // the clone sees the advance
        clock.set(MonoInstant::new(1_200)); // a backwards stamp is clamped, not applied
        assert_eq!(view.now(), MonoInstant::new(1_500));
    }
}
