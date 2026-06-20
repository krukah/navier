mod journal_reader {
    use base::{MonoInstant, WallMs};

    use crate::{JournalReader, JournalWriter, RecordError, SegmentHeader, kind};

    fn header() -> SegmentHeader {
        SegmentHeader::new(MonoInstant::new(1_000), WallMs::new(1_700_000_000_000))
    }

    #[test]
    fn header_and_frames_round_trip() {
        let mut buf = Vec::new();
        let mut w = JournalWriter::create(&mut buf, header()).unwrap();
        w.append(kind::TRADE, 1, b"hello").unwrap();
        w.append(kind::BBO, 2, b"").unwrap();
        w.append(kind::L2_SNAPSHOT, 1, &[0xde, 0xad, 0xbe, 0xef])
            .unwrap();
        w.flush().unwrap();
        let (got_header, mut r) = JournalReader::open(buf.as_slice()).unwrap();
        assert_eq!(got_header, header());
        let f0 = r.next_frame().unwrap().unwrap();
        assert_eq!(
            (f0.tag(), f0.version(), f0.payload()),
            (kind::TRADE, 1, b"hello".as_slice())
        );
        let f1 = r.next_frame().unwrap().unwrap();
        assert_eq!(
            (f1.tag(), f1.version(), f1.payload()),
            (kind::BBO, 2, b"".as_slice())
        );
        let f2 = r.next_frame().unwrap().unwrap();
        assert_eq!(f2.payload(), &[0xde, 0xad, 0xbe, 0xef]);
        assert_eq!(r.next_frame().unwrap(), None);
    }

    #[test]
    fn truncated_trailing_frame_reads_as_clean_end() {
        let mut buf = Vec::new();
        let mut w = JournalWriter::create(&mut buf, header()).unwrap();
        w.append(kind::TRADE, 1, b"intact").unwrap();
        w.flush().unwrap();
        // Append a half-written frame: length says 8 bytes, only 3 follow.
        buf.extend_from_slice(&8u32.to_le_bytes());
        buf.extend_from_slice(&[kind::TRADE, 1, 0xaa]);
        let (_, mut r) = JournalReader::open(buf.as_slice()).unwrap();
        assert_eq!(r.next_frame().unwrap().unwrap().payload(), b"intact");
        assert_eq!(r.next_frame().unwrap(), None);
    }

    #[test]
    fn bad_magic_is_rejected() {
        let err = JournalReader::open(b"XXXX....".as_slice());
        assert!(matches!(err, Err(RecordError::BadMagic)));
    }
}

mod recorder {
    use base::{AssetId, Exec, Level, MonoInstant, Pxx, Qty, Side, WallMs};
    use venue::{MarketEvent, Trade};

    use crate::{JournalReader, Recorder, SegmentHeader, TradeRecord, kind};

    fn header() -> SegmentHeader {
        SegmentHeader::new(MonoInstant::new(0), WallMs::new(0))
    }

    #[test]
    fn records_then_reads_back() {
        let snapshot = MarketEvent::L2Snapshot {
            asset: AssetId::new(0),
            bids: vec![Level::new(Pxx::from_mantissa(100), Qty::from_mantissa(1))],
            asks: vec![Level::new(Pxx::from_mantissa(101), Qty::from_mantissa(2))],
            t_mono: MonoInstant::new(1),
            t_wall: WallMs::new(7),
        };
        let trade = MarketEvent::Trade {
            trade: Trade {
                asset: AssetId::new(0),
                aggressor: Side::Bid,
                exec: Exec::new(Pxx::from_mantissa(100), Qty::from_mantissa(3)),
            },
            t_mono: MonoInstant::new(2),
        };
        let mut recorder = Recorder::new(Vec::new(), header()).unwrap();
        recorder.record(&snapshot, WallMs::new(9)).unwrap();
        recorder.record(&trade, WallMs::new(9)).unwrap();
        recorder.flush().unwrap();
        let bytes = recorder.into_inner();

        let (_, mut reader) = JournalReader::open(bytes.as_slice()).unwrap();
        let first = reader.next_frame().unwrap().unwrap();
        assert_eq!(first.tag(), kind::L2_SNAPSHOT);
        let second = reader.next_frame().unwrap().unwrap();
        assert_eq!(second.tag(), kind::TRADE);
        let decoded = TradeRecord::decode(second.payload()).unwrap();
        assert_eq!(decoded.exec().qty(), Qty::from_mantissa(3));
        assert_eq!(decoded.stamps().mono(), MonoInstant::new(2));
        assert!(reader.next_frame().unwrap().is_none());
    }
}
