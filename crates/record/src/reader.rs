//! Little-endian decode helper for journal payloads. Internal (`pub(crate)`); a forward-
//! only cursor returning `Option`, so a short/garbled body decodes to `None` rather than
//! panicking. The matching encoder is [`Writer`](crate::writer::Writer).

use base::{AssetId, Cloid, Exec, Level, MonoInstant, Oid, Price, Qty, Side, WallMs};

use crate::stamps::Stamps;

pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let out = self.bytes.get(self.at..self.at + N)?.try_into().ok()?;
        self.at += N;
        Some(out)
    }

    pub(crate) fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|b| b[0])
    }

    pub(crate) fn bool(&mut self) -> Option<bool> {
        self.u8().map(|b| b != 0)
    }

    pub(crate) fn u16(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }

    pub(crate) fn u64(&mut self) -> Option<u64> {
        self.take().map(u64::from_le_bytes)
    }

    pub(crate) fn i64(&mut self) -> Option<i64> {
        self.take().map(i64::from_le_bytes)
    }

    pub(crate) fn u128(&mut self) -> Option<u128> {
        self.take().map(u128::from_le_bytes)
    }

    pub(crate) fn asset(&mut self) -> Option<AssetId> {
        self.take().map(u32::from_le_bytes).map(AssetId::new)
    }

    pub(crate) fn side(&mut self) -> Option<Side> {
        match self.u8()? {
            0 => Some(Side::Bid),
            1 => Some(Side::Ask),
            _ => None,
        }
    }

    pub(crate) fn price(&mut self) -> Option<Price> {
        self.i64().map(Price::from_mantissa)
    }

    pub(crate) fn qty(&mut self) -> Option<Qty> {
        self.i64().map(Qty::from_mantissa)
    }

    pub(crate) fn cloid(&mut self) -> Option<Cloid> {
        self.u128().map(Cloid::new)
    }

    pub(crate) fn opt_oid(&mut self) -> Option<Option<Oid>> {
        let present = self.bool()?;
        let raw = self.u64()?;
        Some(present.then_some(Oid::new(raw)))
    }

    pub(crate) fn level(&mut self) -> Option<Level> {
        Some(Level::new(self.price()?, self.qty()?))
    }

    pub(crate) fn exec(&mut self) -> Option<Exec> {
        Some(Exec::new(self.price()?, self.qty()?))
    }

    pub(crate) fn opt_level(&mut self) -> Option<Option<Level>> {
        let present = self.bool()?;
        let level = self.level()?;
        Some(present.then_some(level))
    }

    pub(crate) fn levels(&mut self) -> Option<Vec<Level>> {
        let n = self.u16()?;
        (0..n).map(|_| self.level()).collect()
    }

    pub(crate) fn stamps(&mut self) -> Option<Stamps> {
        let mono = MonoInstant::new(self.u64()?);
        let wall = WallMs::new(self.u64()?);
        let present = self.bool()?;
        let venue = WallMs::new(self.u64()?);
        Some(Stamps::new(mono, wall, present.then_some(venue)))
    }
}
