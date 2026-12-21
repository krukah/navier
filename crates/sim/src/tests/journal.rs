use base::{AssetId, Exec, Level, MonoInstant, Pxx, Qty, Side, WallMs};
use record::{AssetCtxRecord, BboRecord, JournalWriter, L2SnapshotRecord, SegmentHeader, Stamps, TradeRecord, kind};

use crate::{FeatureRow, JournalSource, Replay};

/// Recorded-session builders for the replay tests, in raw mantissas, anchored at mono `1_000`.
pub(super) struct Journal;

impl Journal {
    pub(super) fn lvl(px: i64, sz: i64) -> Level {
        Level::new(Pxx::from_mantissa(px), Qty::from_mantissa(sz))
    }

    fn stamps(mono: u64) -> Stamps {
        Stamps::new(MonoInstant::new(mono), WallMs::new(mono), None)
    }

    fn writer(buf: &mut Vec<u8>) -> JournalWriter<&mut Vec<u8>> {
        JournalWriter::create(buf, SegmentHeader::new(MonoInstant::new(1_000), WallMs::new(0))).unwrap()
    }

    /// Snapshot (3.0 @ 100 / 2.0 @ 100.5), an `aggressor` trade of `size` at 100.5, a BBO, and an
    /// asset-ctx, at monos `1_001..=1_004`; with `control`, a control frame after the snapshot.
    pub(super) fn session(aggressor: Side, size: i64, control: bool) -> Vec<u8> {
        let mut buf = Vec::new();
        let mut w = Self::writer(&mut buf);
        let snap = L2SnapshotRecord::new(
            Self::stamps(1_001),
            AssetId::new(0),
            vec![Self::lvl(10_000_000_000, 300_000_000)],
            vec![Self::lvl(10_050_000_000, 200_000_000)],
        );
        w.append(kind::L2_SNAPSHOT, 1, &snap.encode()).unwrap();
        if control {
            w.append(kind::CONTROL, 1, b"skipme").unwrap();
        }
        let exec = Exec::new(Pxx::from_mantissa(10_050_000_000), Qty::from_mantissa(size));
        let trade = TradeRecord::new(Self::stamps(1_002), AssetId::new(0), aggressor, exec);
        w.append(kind::TRADE, 1, &trade.encode()).unwrap();
        let bbo = BboRecord::new(
            Self::stamps(1_003),
            AssetId::new(0),
            Some(Self::lvl(10_010_000_000, 100_000_000)),
            Some(Self::lvl(10_050_000_000, 100_000_000)),
        );
        w.append(kind::BBO, 1, &bbo.encode()).unwrap();
        let ctx = AssetCtxRecord::new(
            Self::stamps(1_004),
            AssetId::new(0),
            Pxx::from_mantissa(10_025_000_000),
            Pxx::from_mantissa(10_030_000_000),
            1_250,
        );
        w.append(kind::ASSET_CTX, 1, &ctx.encode()).unwrap();
        w.flush().unwrap();
        buf
    }

    /// Full snapshots only: `(mono, best-bid size)` at 100 against 2.0 @ 100.5.
    pub(super) fn snapshots(points: &[(u64, i64)]) -> Vec<u8> {
        let mut buf = Vec::new();
        let mut w = Self::writer(&mut buf);
        for &(t, bid_sz) in points {
            let snap = L2SnapshotRecord::new(
                Self::stamps(t),
                AssetId::new(0),
                vec![Self::lvl(10_000_000_000, bid_sz)],
                vec![Self::lvl(10_050_000_000, 200_000_000)],
            );
            w.append(kind::L2_SNAPSHOT, 1, &snap.encode()).unwrap();
        }
        w.flush().unwrap();
        buf
    }

    /// Replay `buf` through the default harness.
    pub(super) fn replay(buf: &[u8]) -> Vec<FeatureRow> {
        let mut source = JournalSource::open(buf).unwrap();
        Replay::new().run(&mut source)
    }
}
