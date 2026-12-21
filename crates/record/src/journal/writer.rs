//! Little-endian encode helper for journal payloads. Internal (`pub(crate)`); chains so a
//! payload's `encode` reads as one statement. The matching decoder is [`Reader`](crate::journal::Reader).

use base::{AssetId, Cloid, Exec, Level, Oid, Pxx, Qty, Side, WallMs};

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
        self.u8(u8::from(v))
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
        self.u8(u8::from(matches!(s, Side::Ask)))
    }

    pub(crate) fn price(&mut self, p: Pxx) -> &mut Self {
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

    pub(crate) fn exec(&mut self, e: Exec) -> &mut Self {
        self.price(e.price()).qty(e.qty())
    }

    pub(crate) fn opt_level(&mut self, l: Option<Level>) -> &mut Self {
        self.bool(l.is_some())
            .level(l.unwrap_or(Level::new(Pxx::from_mantissa(0), Qty::from_mantissa(0))))
    }

    pub(crate) fn levels(&mut self, ls: &[Level]) -> &mut Self {
        let n = u16::try_from(ls.len()).expect("an L2 side holds far fewer than 65536 levels");
        ls.iter().fold(self.u16(n), |w, l| w.level(*l))
    }

    pub(crate) fn stamps(&mut self, s: Stamps) -> &mut Self {
        self.u64(s.mono().nanos())
            .u64(s.wall().millis())
            .bool(s.venue().is_some())
            .u64(s.venue().unwrap_or(WallMs::new(0)).millis())
    }
}
