"""Reader for the navier tier-1 journal — the live/sim/research parity contract.

Decodes the binary journal `navier record` writes (see crates/record), matching the Rust
encoding byte-for-byte. Pure stdlib so it runs anywhere; hands rows to Polars for analysis
when it is installed. This is the Python side of ADR-0003: research computes features over
the recorded format, and a feature computed here must equal the one computed live in Rust.

Format (all little-endian):
  segment header : b"NVJ1" | u16 version | u64 mono_anchor | u64 wall_anchor
  frame          : u32 payload_len | u8 tag | u8 schema_version | payload[payload_len]
  stamps (25B)   : u64 mono | u64 wall | u8 venue_present | u64 venue
  price/qty      : i64 mantissa, scaled by 10^8

A truncated trailing frame (process killed mid-append) reads as clean end-of-stream.

Usage:  python3 navier_journal.py <file.journal>
"""

from __future__ import annotations

import struct
import sys
from dataclasses import dataclass

MAGIC = b"NVJ1"
SCALE = 100_000_000  # 10^SCALE_DECIMALS

# Frame tags — mirror crates/record/src/framing.rs `kind`.
L2_SNAPSHOT, BBO, TRADE, ASSET_CTX, OWN_ORDER, OWN_FILL, CONTROL = range(7)
SIDE = {0: "bid", 1: "ask"}


@dataclass
class Stamps:
    mono: int
    wall: int
    venue: int | None


@dataclass
class Trade:
    stamps: Stamps
    asset: int
    side: str
    price: float
    qty: float


@dataclass
class Bbo:
    stamps: Stamps
    asset: int
    bid: tuple[float, float] | None  # (price, qty)
    ask: tuple[float, float] | None


@dataclass
class L2Snapshot:
    stamps: Stamps
    asset: int
    bids: list[tuple[float, float]]
    asks: list[tuple[float, float]]


@dataclass
class AssetCtx:
    stamps: Stamps
    asset: int
    oracle: float
    mark: float
    funding: float  # hourly rate


class _Cursor:
    """Forward-only reader over one payload body, mirroring crates/record/src/reader.rs."""

    def __init__(self, payload: bytes):
        self.buf = payload
        self.at = 0

    def _take(self, fmt: str):
        out = struct.unpack_from(fmt, self.buf, self.at)
        self.at += struct.calcsize(fmt)
        return out

    def u8(self) -> int:
        return self._take("<B")[0]

    def u16(self) -> int:
        return self._take("<H")[0]

    def u32(self) -> int:
        return self._take("<I")[0]

    def price_or_qty(self) -> float:
        return self._take("<q")[0] / SCALE

    def stamps(self) -> Stamps:
        mono, wall, present, venue = self._take("<QQBQ")
        return Stamps(mono, wall, venue if present else None)

    def level(self) -> tuple[float, float]:
        return (self.price_or_qty(), self.price_or_qty())

    def opt_level(self) -> tuple[float, float] | None:
        present = self.u8()
        level = self.level()
        return level if present else None


def frames(buf: bytes):
    """Yield (tag, schema_version, payload) for each frame after the header."""
    if buf[:4] != MAGIC:
        raise ValueError("not a navier journal (bad magic)")
    version, _mono_anchor, _wall_anchor = struct.unpack_from("<HQQ", buf, 4)
    at = 22
    while at + 6 <= len(buf):
        (length,) = struct.unpack_from("<I", buf, at)
        tag, schema = buf[at + 4], buf[at + 5]
        start, end = at + 6, at + 6 + length
        if end > len(buf):
            break  # truncated trailing frame — clean end of stream
        yield tag, schema, buf[start:end]
        at = end


def decode(tag: int, payload: bytes):
    """Decode one frame payload into a record (or None for kinds we don't model yet)."""
    c = _Cursor(payload)
    if tag == TRADE:
        return Trade(c.stamps(), c.u32(), SIDE[c.u8()], c.price_or_qty(), c.price_or_qty())
    if tag == BBO:
        return Bbo(c.stamps(), c.u32(), c.opt_level(), c.opt_level())
    if tag == L2_SNAPSHOT:
        stamps, asset = c.stamps(), c.u32()
        bids = [c.level() for _ in range(c.u16())]
        asks = [c.level() for _ in range(c.u16())]
        return L2Snapshot(stamps, asset, bids, asks)
    if tag == ASSET_CTX:
        return AssetCtx(c.stamps(), c.u32(), c.price_or_qty(), c.price_or_qty(), c.price_or_qty())
    return None


def load(path: str) -> list:
    """Decode every frame in a journal into a flat list of records."""
    with open(path, "rb") as f:
        buf = f.read()
    return [r for tag, _ver, payload in frames(buf) if (r := decode(tag, payload)) is not None]


def microprice(snap: L2Snapshot) -> float | None:
    """Best-level weighted mid `I·ask + (1−I)·bid` — the same closed-form anchor navier-book
    exposes (SIGNALS §2.2). The parity target: this must equal the Rust value on the same book.
    """
    if not snap.bids or not snap.asks:
        return None
    (pb, vb), (pa, va) = max(snap.bids), min(snap.asks)
    if vb + va == 0:
        return None
    imbalance = vb / (vb + va)
    return imbalance * pa + (1 - imbalance) * pb


def depth_imbalance(snap: L2Snapshot, levels: int, rho: float) -> float | None:
    """L-level depth-weighted imbalance `I^(L) = W_bid/(W_bid+W_ask)`, weights `rho^rank` from
    the touch (SIGNALS §3). The parity mirror of `signal::DepthImbalance` with `ExpDecay`."""
    def weigh(side: list[tuple[float, float]]) -> float:
        return sum(rho**rank * sz for rank, (_, sz) in enumerate(side[:levels]))

    wbid = weigh(sorted(snap.bids, reverse=True))  # highest price first
    wask = weigh(sorted(snap.asks))                # lowest price first
    return wbid / (wbid + wask) if wbid + wask > 0 else None


def main(path: str) -> None:
    records = load(path)
    snaps = [r for r in records if isinstance(r, L2Snapshot)]
    bbos = [r for r in records if isinstance(r, Bbo)]
    trades = [r for r in records if isinstance(r, Trade)]
    ctxs = [r for r in records if isinstance(r, AssetCtx)]
    print(f"{path}: {len(snaps)} snapshots, {len(bbos)} bbo, {len(trades)} trades, {len(ctxs)} asset-ctx")
    if ctxs:
        c = ctxs[-1]
        print(f"  last ctx: oracle {c.oracle:.1f}  mark {c.mark:.1f}  funding {c.funding:.7f}/hr")
    if snaps:
        s = snaps[0]
        (pb, _), (pa, _) = max(s.bids), min(s.asks)
        print(f"  first snapshot: best bid {pb:.1f}  best ask {pa:.1f}  microprice {microprice(s):.3f}")
    if trades:
        t = trades[-1]
        print(f"  last trade: {t.side} {t.qty:g} @ {t.price:.1f}")
    try:
        import polars as pl

        df = pl.DataFrame(
            {"mono": [t.stamps.mono for t in trades], "side": [t.side for t in trades],
             "price": [t.price for t in trades], "qty": [t.qty for t in trades]}
        )
        print(f"  polars: {df.height} trades, mean px {df['price'].mean():.1f}")
    except ImportError:
        print("  (install polars for DataFrame analysis: pip install polars)")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: python3 navier_journal.py <file.journal>")
    main(sys.argv[1])
