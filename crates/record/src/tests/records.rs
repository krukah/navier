mod asset_ctx_record {
    use base::{AssetId, Pxx};

    use crate::AssetCtxRecord;
    use crate::tests::fixture::Fixture;

    #[test]
    fn asset_ctx_round_trips() {
        let r = AssetCtxRecord::new(
            Fixture::stamps(),
            AssetId::new(0),
            Pxx::from_mantissa(50),
            Pxx::from_mantissa(51),
            -1234,
        );
        assert_eq!(AssetCtxRecord::decode(&r.encode()), Some(r));
    }
}

mod bbo_record {
    use base::{AssetId, MonoInstant, WallMs};

    use crate::tests::fixture::Fixture;
    use crate::{BboRecord, JournalReader, JournalWriter, SegmentHeader, kind};

    #[test]
    fn bbo_round_trips_with_missing_side() {
        let r = BboRecord::new(Fixture::stamps(), AssetId::new(0), Some(Fixture::lvl(100, 2)), None);
        assert_eq!(BboRecord::decode(&r.encode()), Some(r));
    }

    #[test]
    fn records_round_trip_through_journal_frames() {
        let mut buf = Vec::new();
        let mut w = JournalWriter::create(&mut buf, SegmentHeader::new(MonoInstant::new(0), WallMs::new(0))).unwrap();
        let bbo =
            BboRecord::new(Fixture::stamps(), AssetId::new(0), Some(Fixture::lvl(100, 2)), Some(Fixture::lvl(101, 3)));
        w.append(kind::BBO, BboRecord::SCHEMA_VERSION, &bbo.encode()).unwrap();
        w.flush().unwrap();
        let (_, mut r) = JournalReader::open(buf.as_slice()).unwrap();
        let frame = r.next_frame().unwrap().unwrap();
        assert_eq!(frame.tag(), kind::BBO);
        assert_eq!(BboRecord::decode(frame.payload()), Some(bbo));
    }
}

mod l2_snapshot_record {
    use base::AssetId;

    use crate::L2SnapshotRecord;
    use crate::tests::fixture::Fixture;

    #[test]
    fn l2_snapshot_round_trips() {
        let r = L2SnapshotRecord::new(
            Fixture::stamps(),
            AssetId::new(1),
            vec![Fixture::lvl(100, 1), Fixture::lvl(99, 5)],
            vec![Fixture::lvl(101, 2)],
        );
        assert_eq!(L2SnapshotRecord::decode(&r.encode()), Some(r.clone()));
        assert_eq!(r.bids().len(), 2);
    }
}

mod own_fill_record {
    use base::{AssetId, Cloid, Side};

    use crate::OwnFillRecord;
    use crate::tests::fixture::Fixture;

    #[test]
    fn own_fill_round_trips() {
        let r = OwnFillRecord::new(
            Fixture::stamps(),
            AssetId::new(0),
            Cloid::new(7),
            Side::Ask,
            Fixture::exec(100, 2),
            -5,
            true,
        );
        assert_eq!(OwnFillRecord::decode(&r.encode()), Some(r));
    }
}

mod own_order_record {
    use base::{AssetId, Cloid, Oid, Side};

    use crate::tests::fixture::Fixture;
    use crate::{OrderStatus, OwnOrderRecord};

    #[test]
    fn own_order_round_trips() {
        let r = OwnOrderRecord::new(
            Fixture::stamps(),
            AssetId::new(0),
            Cloid::new(0xdead_beef),
            Some(Oid::new(99)),
            OrderStatus::Resting,
            Side::Bid,
            Fixture::exec(100, 3),
        );
        assert_eq!(OwnOrderRecord::decode(&r.encode()), Some(r));
    }
}

mod trade_record {
    use base::{AssetId, Exec, Pxx, Qty, Side};

    use crate::tests::fixture::Fixture;
    use crate::{L2SnapshotRecord, OwnOrderRecord, TradeRecord};

    #[test]
    fn trade_round_trips() {
        let exec = Exec::new(Pxx::from_mantissa(101), Qty::from_mantissa(9));
        let r = TradeRecord::new(Fixture::stamps(), AssetId::new(2), Side::Ask, exec);
        assert_eq!(TradeRecord::decode(&r.encode()), Some(r));
    }

    #[test]
    fn short_payloads_decode_to_none() {
        assert_eq!(TradeRecord::decode(&[0u8; 4]), None);
        assert_eq!(L2SnapshotRecord::decode(&[0u8; 2]), None);
        assert_eq!(OwnOrderRecord::decode(&[0u8; 8]), None);
    }
}
