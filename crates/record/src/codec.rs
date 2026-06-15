//! Shared little-endian encode/decode helpers for journal payloads. Internal
//! (`pub(crate)`): every payload type in `events` builds on these so the byte layout
//! lives in one place. `Writer` chains; `Reader` is a forward-only cursor returning
//! `Option` so a short/garbled body decodes to `None` rather than panicking.

use base::{AssetId, Cloid, Level, MonoInstant, Oid, Price, Qty, Side, WallMs};

use crate::stamps::Stamps;

pub(crate) struct Writer<'a>(&'a mut Vec<u8>);

impl<'a> Writer<'a> {
    pub(crate) fn new(buf: &'a mut Vec<u8>) -> Self {
        Self(buf)
    }

    pub(crate) fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }

    pub(crate) fn bool(&mut self, v: bool) -> &mut Self {
        self.u8(v as u8)
    }

    pub(crate) fn u16(&mut self, v: u16) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub(crate) fn u64(&mut self, v: u64) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub(crate) fn i64(&mut self, v: i64) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub(crate) fn u128(&mut self, v: u128) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub(crate) fn asset(&mut self, a: AssetId) -> &mut Self {
        self.0.extend_from_slice(&a.index().to_le_bytes());
        self
    }

    pub(crate) fn side(&mut self, s: Side) -> &mut Self {
        self.u8(matches!(s, Side::Ask) as u8)
    }

    pub(crate) fn price(&mut self, p: Price) -> &mut Self {
        self.i64(p.mantissa())
    }

    pub(crate) fn qty(&mut self, q: Qty) -> &mut Self {
        self.i64(q.mantissa())
    }

    pub(crate) fn cloid(&mut self, c: Cloid) -> &mut Self {
        self.u128(c.get())
    }

    pub(crate) fn opt_oid(&mut self, o: Option<Oid>) -> &mut Self {
        self.bool(o.is_some()).u64(o.map_or(0, Oid::get))
    }

    pub(crate) fn level(&mut self, l: Level) -> &mut Self {
        self.price(l.price()).qty(l.qty())
    }

    pub(crate) fn opt_level(&mut self, l: Option<Level>) -> &mut Self {
        self.bool(l.is_some())
            .level(l.unwrap_or(Level::new(Price::from_mantissa(0), Qty::from_mantissa(0))))
    }

    pub(crate) fn levels(&mut self, ls: &[Level]) -> &mut Self {
        ls.iter()
            .fold(self.u16(ls.len() as u16), |w, l| w.level(*l))
    }

    pub(crate) fn stamps(&mut self, s: Stamps) -> &mut Self {
        self.u64(s.mono().0)
            .u64(s.wall().0)
            .bool(s.venue().is_some())
            .u64(s.venue().unwrap_or(WallMs(0)).0)
    }
}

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
        let mono = MonoInstant(self.u64()?);
        let wall = WallMs(self.u64()?);
        let present = self.bool()?;
        let venue = WallMs(self.u64()?);
        Some(Stamps::new(mono, wall, present.then_some(venue)))
    }
}
