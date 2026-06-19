"""navier signal visualizations — CVD, OFI, VPIN, microprice.

Renders intuition figures straight from a recorded `navier signals` CSV (the
`t_mono,asset,...,microprice,...,cvd,ofi,vpin,...` schema emitted by `app`).
Pure stdlib: every figure is authored as SVG (crisp, embeddable in the docs),
then the animated versions rasterize per-frame SVG via `rsvg-convert` and stitch
GIF + MP4 via `ffmpeg`. No third-party deps — matches the rest of `research/`.

  python3 research/viz.py data/signals-live1h.csv            # all four, static + animated
  python3 research/viz.py data/signals-live1h.csv --asset 0 --static
  python3 research/viz.py data/signals-live1h.csv --animate --fps 18

Outputs land in <out>/ (default research/figures/): <sig>.svg, <sig>.gif, <sig>.mp4.

Signal semantics (from crates/signal, the parity contract):
  - CVD  cumulative  Σ aggressor·size over trades ≤ t          → the divergence line vs price
  - OFI  windowed    OFI_k = Σ_{n∈k} e_n queue flow             → Cont–Kukanov–Stoikov ΔP≈β·OFI
  - VPIN volume-clock toxicity over equal-volume buckets        → defensive widen/pull trigger
  - microprice = mid + g(I,S), the imbalance-adjusted anchor    → leads mid as imbalance tilts
"""

from __future__ import annotations

import argparse
import array
import concurrent.futures as cf
import csv
import math
import os
import shutil
import subprocess
import sys
import tempfile

W, H = 960, 540  # even dims (yuv420p-friendly for MP4)

# Dark "quant terminal" palette.
BG = "#0d1117"
GRID = "#21262d"
FRAME = "#30363d"
AXIS = "#8b949e"
TITLE = "#e6edf3"
SUB = "#768390"
BLUE = "#58a6ff"
GREEN = "#3fb950"
RED = "#f85149"
GOLD = "#d29922"
PINK = "#db61a2"
PURPLE = "#a371f7"
FONT = "ui-monospace, Menlo, Consolas, monospace"


# ----------------------------------------------------------------------------- data


class Series:
    """Per-asset signal columns as compact stdlib arrays, time re-based to 0s."""

    def __init__(self):
        self.t = array.array("d")
        self.mid = array.array("d")
        self.cvd = array.array("d")
        self.ofi = array.array("d")
        self.vpin = array.array("d")  # NaN where unpopulated
        self.imb = array.array("d")
        self.micro = array.array("d")

    def __len__(self):
        return len(self.t)


def load(path: str, asset: int) -> Series:
    s = Series()
    t0 = None
    with open(path, newline="") as f:
        for row in csv.DictReader(f):
            if int(row["asset"]) != asset:
                continue
            t = int(row["t_mono"]) / 1e9
            if t0 is None:
                t0 = t
            s.t.append(t - t0)
            s.mid.append(float(row["mid"]))
            s.cvd.append(float(row["cvd"]))
            s.ofi.append(float(row["ofi"]))
            v = row["vpin"]
            s.vpin.append(float(v) if v not in ("", "nan", "NaN") else math.nan)
            s.imb.append(float(row["imbalance"]))
            s.micro.append(float(row["microprice"]))
    if not len(s):
        sys.exit(f"no rows for asset {asset} in {path}")
    return s


# ----------------------------------------------------------------------------- svg


class Box:
    """A pixel rectangle with a data coordinate frame; maps data → pixels."""

    def __init__(self, x, y, w, h, xr, yr):
        self.x, self.y, self.w, self.h = x, y, w, h
        self.x0, self.x1 = xr
        self.y0, self.y1 = yr

    def sx(self, v):
        d = self.x1 - self.x0
        return self.x + (0 if d == 0 else (v - self.x0) / d * self.w)

    def sy(self, v):
        d = self.y1 - self.y0
        return self.y + self.h - (0 if d == 0 else (v - self.y0) / d * self.h)


def esc(t):
    return str(t).replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def text(x, y, t, fill=AXIS, size=12, anchor="start", weight="normal"):
    return (
        f'<text x="{x:.1f}" y="{y:.1f}" fill="{fill}" font-size="{size}" '
        f'font-family="{FONT}" font-weight="{weight}" text-anchor="{anchor}">{esc(t)}</text>'
    )


def line(x1, y1, x2, y2, color, width=1.0, dash=None, opacity=1.0):
    d = f' stroke-dasharray="{dash}"' if dash else ""
    return (
        f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" '
        f'stroke="{color}" stroke-width="{width}"{d} opacity="{opacity}"/>'
    )


def polyline(box, xs, ys, color, width=1.6, opacity=1.0):
    pts = " ".join(f"{box.sx(x):.1f},{box.sy(y):.1f}" for x, y in zip(xs, ys))
    return (
        f'<polyline fill="none" stroke="{color}" stroke-width="{width}" '
        f'opacity="{opacity}" stroke-linejoin="round" points="{pts}"/>'
    )


def area(box, xs, ys, base, color, opacity=0.18):
    if not xs:
        return ""
    pts = [f"{box.sx(xs[0]):.1f},{box.sy(base):.1f}"]
    pts += [f"{box.sx(x):.1f},{box.sy(y):.1f}" for x, y in zip(xs, ys)]
    pts.append(f"{box.sx(xs[-1]):.1f},{box.sy(base):.1f}")
    return f'<polygon fill="{color}" opacity="{opacity}" points="{" ".join(pts)}"/>'


def dot(cx, cy, r, color, opacity=1.0):
    return f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="{r:.1f}" fill="{color}" opacity="{opacity}"/>'


def nice_ticks(lo, hi, n=5):
    if hi <= lo:
        hi = lo + 1.0
    raw = (hi - lo) / n
    mag = 10 ** math.floor(math.log10(raw)) if raw > 0 else 1.0
    step = mag
    for m in (1, 2, 2.5, 5, 10):
        if (hi - lo) / (m * mag) <= n:
            step = m * mag
            break
    v = math.ceil(lo / step) * step
    out = []
    while v <= hi + step * 1e-6:
        out.append(v)
        v += step
    return out


def fmt(v):
    a = abs(v)
    if a == 0:
        return "0"
    if a >= 1000:
        return f"{v:,.0f}"
    if a >= 1:
        return f"{v:.2f}".rstrip("0").rstrip(".")
    return f"{v:.4f}".rstrip("0").rstrip(".")


def grid(box, xticks, yticks, yfmt=fmt, xfmt=None, ylab=True):
    out = [f'<rect x="{box.x}" y="{box.y}" width="{box.w}" height="{box.h}" fill="none" stroke="{FRAME}"/>']
    for v in yticks:
        py = box.sy(v)
        if box.y - 1 <= py <= box.y + box.h + 1:
            out.append(line(box.x, py, box.x + box.w, py, GRID, 1.0))
            if ylab:
                out.append(text(box.x - 6, py + 4, yfmt(v), AXIS, 11, "end"))
    for v in xticks:
        px = box.sx(v)
        if box.x - 1 <= px <= box.x + box.w + 1:
            out.append(line(px, box.y, px, box.y + box.h, GRID, 1.0))
            if xfmt:
                out.append(text(px, box.y + box.h + 16, xfmt(v), AXIS, 11, "middle"))
    return "".join(out)


def legend(items, x, y):
    out = []
    for label, color in items:
        out.append(f'<rect x="{x}" y="{y - 9}" width="14" height="3" rx="1.5" fill="{color}"/>')
        out.append(text(x + 20, y, label, SUB, 12))
        x += 28 + len(label) * 7.4
    return "".join(out)


def svg_doc(body):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" '
        f'viewBox="0 0 {W} {H}">'
        f'<rect width="{W}" height="{H}" fill="{BG}"/>{body}</svg>'
    )


def header(title, subtitle):
    return text(40, 34, title, TITLE, 18, "start", "bold") + text(40, 54, subtitle, SUB, 12)


def tsfmt(v):
    return f"{int(v // 60)}:{int(v % 60):02d}"


# ----------------------------------------------------------------------------- figures
# Each builder takes `reveal` ∈ (0,1]: the fraction of the series drawn, with axes
# pinned to the full extent — so the static figure (reveal=1) and every animation
# frame share one coordinate frame.


def downsample(idx_hi, target):
    step = max(1, idx_hi // target)
    return range(0, idx_hi, step)


def fig_cvd(s: Series, reveal=1.0):
    n = len(s)
    cut = max(2, int(n * reveal))
    px, pw = 70, W - 110
    top = Box(px, 78, pw, 190, (s.t[0], s.t[-1]), (min(s.mid), max(s.mid)))
    blo, bhi = min(s.cvd), max(s.cvd)
    pad = (bhi - blo) * 0.08 or 1.0
    bot = Box(px, 300, pw, 180, (s.t[0], s.t[-1]), (blo - pad, bhi + pad))
    out = [header("CVD vs price — order-flow divergence",
                  "cumulative signed trade-flow (buy−sell) under mid; price up + CVD down = unsupported")]
    xt = nice_ticks(s.t[0], s.t[-1], 6)
    out.append(grid(top, xt, nice_ticks(top.y0, top.y1, 4)))
    out.append(grid(bot, xt, nice_ticks(blo, bhi, 4), xfmt=tsfmt))
    out.append(text(px, 72, "mid", BLUE, 12))
    out.append(text(px, 294, "CVD", GOLD, 12))
    sel = list(downsample(cut, 1400))
    if sel and sel[-1] != cut - 1:
        sel.append(cut - 1)
    out.append(polyline(top, [s.t[i] for i in sel], [s.mid[i] for i in sel], BLUE, 1.8))
    z = bot.sy(0)
    out.append(line(bot.x, z, bot.x + bot.w, z, SUB, 1.0, "3 3"))
    cx = [s.t[i] for i in sel]
    cy = [s.cvd[i] for i in sel]
    col = GREEN if cy[-1] >= 0 else RED
    out.append(area(bot, cx, cy, 0.0, col, 0.16))
    out.append(polyline(bot, cx, cy, col, 1.8))
    out.append(text(bot.x + bot.w, bot.y + bot.h + 16, "time (mm:ss)", SUB, 11, "end"))
    out.append(dot(top.sx(cx[-1]), top.sy(cy and s.mid[cut - 1]), 3.2, BLUE))
    out.append(dot(bot.sx(cx[-1]), bot.sy(cy[-1]), 3.2, col))
    return svg_doc("".join(out))


def _ols(xs, ys):
    n = len(xs)
    if n < 2:
        return 0.0, 0.0, 0.0
    mx, my = sum(xs) / n, sum(ys) / n
    sxx = sum((x - mx) ** 2 for x in xs)
    syy = sum((y - my) ** 2 for y in ys)
    sxy = sum((x - mx) * (y - my) for x, y in zip(xs, ys))
    if sxx == 0:
        return 0.0, my, 0.0
    b = sxy / sxx
    r2 = (sxy * sxy) / (sxx * syy) if syy > 0 else 0.0
    return b, my - b * mx, r2


def fig_ofi(s: Series, reveal=1.0):
    # Cont–Kukanov–Stoikov: contemporaneous mid change vs net best-queue flow.
    xa, ya = [], []
    for i in range(1, len(s)):
        xa.append(s.ofi[i])
        ya.append(s.mid[i] - s.mid[i - 1])
    # Axes pinned to the full-data extent so frames don't "breathe" as points accumulate.
    xm = max(abs(_pct(xa, 1)), abs(_pct(xa, 99))) or 1.0
    ym = max(abs(_pct(ya, 1)), abs(_pct(ya, 99))) or 1.0
    xlo, xhi, ylo, yhi = -xm, xm, -ym, ym
    cut = max(2, int(len(xa) * reveal))
    xs, ys = xa[:cut], ya[:cut]
    box = Box(78, 86, W - 130, H - 150, (xlo, xhi), (ylo, yhi))
    out = [header("OFI → price impact   (Cont–Kukanov–Stoikov)",
                  "ΔP ≈ β·OFI + ε — each point one interval; bold = mean Δmid per OFI bin")]
    out.append(grid(box, nice_ticks(xlo, xhi, 6), nice_ticks(ylo, yhi, 6), xfmt=fmt))
    out.append(line(box.sx(0), box.y, box.sx(0), box.y + box.h, SUB, 1.0, "3 3"))
    out.append(line(box.x, box.sy(0), box.x + box.w, box.sy(0), SUB, 1.0, "3 3"))
    for i in downsample(len(xs), 3500):
        x, y = xs[i], ys[i]
        if xlo <= x <= xhi and ylo <= y <= yhi:
            out.append(dot(box.sx(x), box.sy(y), 1.6, AXIS, 0.28))
    # binned mean — the clean linear signal through quantized Δmid noise.
    nb = 16
    sums = [[0.0, 0] for _ in range(nb)]
    for x, y in zip(xs, ys):
        if xlo <= x < xhi:
            b = min(nb - 1, int((x - xlo) / (xhi - xlo) * nb))
            sums[b][0] += y
            sums[b][1] += 1
    bx, by = [], []
    for b in range(nb):
        if sums[b][1] >= 3:
            bx.append(xlo + (b + 0.5) / nb * (xhi - xlo))
            by.append(sums[b][0] / sums[b][1])
    beta, a, r2 = _ols(xs, ys)
    out.append(line(box.sx(xlo), box.sy(a + beta * xlo), box.sx(xhi), box.sy(a + beta * xhi), BLUE, 2.2))
    for x, y in zip(bx, by):
        if ylo <= y <= yhi:
            out.append(dot(box.sx(x), box.sy(y), 3.6, GOLD))
    out.append(text(box.x + box.w, box.y + box.h + 28, "OFI  (net best-queue flow, units)", SUB, 11, "end"))
    out.append(text(20, box.y + box.h / 2, "Δmid", SUB, 11, "middle"))
    out.append(text(box.x + 14, box.y + 22, f"β = {beta:.3e}", BLUE, 13, "start", "bold"))
    out.append(text(box.x + 14, box.y + 40, f"R² = {r2:.3f}", SUB, 12))
    out.append(text(box.x + 14, box.y + 56, f"N = {len(xs):,}", SUB, 12))
    return svg_doc("".join(out))


def _pct(xs, p):
    if not xs:
        return 0.0
    v = sorted(xs)
    k = min(len(v) - 1, max(0, int(p / 100 * (len(v) - 1))))
    return v[k]


def fig_vpin(s: Series, reveal=1.0):
    n = len(s)
    cut = max(2, int(n * reveal))
    px, pw = 70, W - 110
    vals = [v for v in s.vpin[:cut] if not math.isnan(v)]
    vhi = max(vals) if vals else 0.4
    box = Box(px, 86, pw, H - 170, (s.t[0], s.t[-1]), (0.0, vhi * 1.12))
    midbox = Box(px, 86, pw, H - 170, (s.t[0], s.t[-1]), (min(s.mid), max(s.mid)))
    out = [header("VPIN — order-flow toxicity (volume clock)",
                  "|buy−sell| volume per equal-volume bucket; spikes = one-sided/informed flow → widen or pull")]
    out.append(grid(box, nice_ticks(s.t[0], s.t[-1], 6), nice_ticks(0, vhi * 1.12, 5), xfmt=tsfmt))
    # toxic threshold (high decile of revealed VPIN) + shading.
    thr = _pct(vals, 80) if vals else vhi
    out.append(line(box.x, box.sy(thr), box.x + box.w, box.sy(thr), RED, 1.2, "4 3", 0.7))
    out.append(text(box.x + 4, box.sy(thr) - 5, "toxic threshold", RED, 11, "start"))
    sel = [i for i in downsample(cut, 1400)]
    mt = [s.t[i] for i in sel]
    out.append(polyline(midbox, mt, [s.mid[i] for i in sel], BLUE, 1.2, 0.45))
    # VPIN line, segmented to skip NaN gaps; shade toxic stretches.
    xs, ys = [], []
    for i in sel:
        v = s.vpin[i]
        if math.isnan(v):
            continue
        xs.append(s.t[i])
        ys.append(v)
    if xs:
        out.append(area(box, xs, ys, 0.0, PINK, 0.10))
        out.append(polyline(box, xs, ys, PINK, 1.9))
        for x, y in zip(xs, ys):
            if y >= thr:
                out.append(dot(box.sx(x), box.sy(y), 2.2, RED, 0.85))
        out.append(dot(box.sx(xs[-1]), box.sy(ys[-1]), 3.4, PINK))
    out.append(legend([("VPIN", PINK), ("mid (faint)", BLUE)], px, 74))
    out.append(text(box.x + box.w, box.y + box.h + 28, "time (mm:ss)", SUB, 11, "end"))
    return svg_doc("".join(out))


def _micro_window(s: Series, width):
    """Pick the window of `width` samples with the richest imbalance swing — imbalance is
    the driver, so this surfaces the cleanest g-tracks-I segment rather than a spread spike."""
    best, bi = -1.0, 0
    step = max(1, width // 10)
    for start in range(0, max(1, len(s) - width), step):
        seg = s.imb[start:start + width]
        m = sum(seg) / len(seg)
        var = sum((x - m) ** 2 for x in seg)
        if var > best:
            best, bi = var, start
    return bi, min(len(s), bi + width)


def fig_micro(s: Series, reveal=1.0, window=None):
    # At BTC's price the micro−mid gap (≤ half-spread) is invisible beside a dollar move,
    # so plot the lean itself — g = microprice − mid — against imbalance. They co-move:
    # I above ½ (bid-heavy) ⇒ g > 0, the anchor leans up toward the likely next move.
    lo, hi = window
    n = hi - lo
    cut = lo + max(2, int(n * reveal))
    px, pw = 78, W - 120
    g = [s.micro[i] - s.mid[i] for i in range(lo, hi)]
    glo, ghi = _pct(g, 2), _pct(g, 98)  # clip rare wide-spread spikes so the bulk lean is legible
    m = max(abs(glo), abs(ghi)) or 1e-3
    glo, ghi = -m, m
    pad = 2 * m * 0.18
    gbox = Box(px, 90, pw, 296, (s.t[lo], s.t[hi - 1]), (glo - pad, ghi + pad))
    imb = Box(px, 412, pw, 84, (s.t[lo], s.t[hi - 1]), (0.0, 1.0))
    out = [header("Microprice − mid = g(I, S) — the imbalance lean",
                  "the anchor's offset from mid (price units); tracks imbalance I off ½, the side the book leans")]
    out.append(grid(gbox, nice_ticks(s.t[lo], s.t[hi - 1], 6), nice_ticks(glo - pad, ghi + pad, 5)))
    out.append(grid(imb, nice_ticks(s.t[lo], s.t[hi - 1], 6), [0.0, 0.5, 1.0], xfmt=tsfmt))
    sel = list(range(lo, cut, max(1, (cut - lo) // 1200)))
    if sel and sel[-1] != cut - 1:
        sel.append(cut - 1)
    gx = [s.t[i] for i in sel]
    gy = [s.micro[i] - s.mid[i] for i in sel]
    z = gbox.sy(0.0)
    out.append(line(gbox.x, z, gbox.x + gbox.w, z, SUB, 1.0, "3 3"))
    out.append(text(gbox.x - 6, z + 4, "0", AXIS, 11, "end"))
    out.append(area(gbox, gx, gy, 0.0, PURPLE, 0.16))
    out.append(polyline(gbox, gx, gy, PURPLE, 1.9))
    out.append(text(px, 84, "microprice − mid", PURPLE, 12))
    out.append(line(imb.x, imb.sy(0.5), imb.x + imb.w, imb.sy(0.5), SUB, 1.0, "3 3"))
    out.append(area(imb, gx, [s.imb[i] for i in sel], 0.5, GREEN, 0.14))
    out.append(polyline(imb, gx, [s.imb[i] for i in sel], GREEN, 1.5))
    out.append(text(px, 406, "imbalance  I = V_bid / (V_bid + V_ask)", GREEN, 11))
    out.append(text(imb.x - 6, imb.sy(0.5) + 4, "½", AXIS, 11, "end"))
    out.append(dot(gbox.sx(gx[-1]), gbox.sy(gy[-1]), 3.4, PURPLE))
    out.append(dot(imb.sx(gx[-1]), imb.sy(s.imb[cut - 1]), 3.0, GREEN))
    out.append(text(imb.x + imb.w, imb.y + imb.h + 16, "time (mm:ss)", SUB, 11, "end"))
    return svg_doc("".join(out))


# ----------------------------------------------------------------------------- render


def write_static(outdir, name, svg):
    p = os.path.join(outdir, f"{name}.svg")
    with open(p, "w") as f:
        f.write(svg)
    print(f"  static  {p}")
    return p


def _magick():
    return shutil.which("magick") or shutil.which("convert")


def animate(outdir, name, frame_svgs, fps):
    # rsvg-convert rasterizes each SVG frame; ImageMagick assembles the GIF. (We'd use ffmpeg
    # for an MP4 too, but the system build is missing its openssl/libssh dylibs — see --mp4 note.)
    if not shutil.which("rsvg-convert") or not _magick():
        print("  skip animation: need rsvg-convert + ImageMagick (magick/convert) on PATH")
        return
    with tempfile.TemporaryDirectory() as tmp:
        jobs, pngs = [], []
        for i, svg in enumerate(frame_svgs):
            sp = os.path.join(tmp, f"f{i:04d}.svg")
            pp = sp[:-4] + ".png"
            with open(sp, "w") as f:
                f.write(svg)
            jobs.append(["rsvg-convert", "-w", str(W), "-h", str(H), "-o", pp, sp])
            pngs.append(pp)
        with cf.ThreadPoolExecutor(max_workers=min(8, (os.cpu_count() or 4))) as ex:
            list(ex.map(lambda a: subprocess.run(a, check=True), jobs))
        gif = os.path.join(outdir, f"{name}.gif")
        delay = max(2, round(100 / fps))
        subprocess.run(
            [_magick(), "-delay", str(delay), "-loop", "0", *pngs, "-layers", "Optimize", gif],
            check=True,
        )
        print(f"  animated {gif}  ({len(frame_svgs)} frames @ {fps}fps)")


def eased(n):
    """n frames of reveal fraction with a settle hold at the end (cosine ease-in)."""
    out = []
    for k in range(n):
        u = (k + 1) / n
        out.append(0.5 - 0.5 * math.cos(math.pi * u) if u < 1 else 1.0)
    out += [1.0] * max(4, n // 12)  # hold the final frame
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("csv")
    ap.add_argument("--asset", type=int, default=0)
    ap.add_argument("--out", default="research/figures")
    ap.add_argument("--frames", type=int, default=90)
    ap.add_argument("--fps", type=int, default=18)
    ap.add_argument("--static", action="store_true", help="static SVG only")
    ap.add_argument("--animate", action="store_true", help="animated GIF/MP4 only")
    ap.add_argument("--only", default="", help="comma list: cvd,ofi,vpin,micro")
    a = ap.parse_args()
    do_static = a.static or not a.animate
    do_anim = a.animate or not a.static
    os.makedirs(a.out, exist_ok=True)

    print(f"loading {a.csv} (asset {a.asset}) …")
    s = load(a.csv, a.asset)
    print(f"  {len(s):,} rows, {s.t[-1] / 60:.1f} min")
    mwin = _micro_window(s, min(len(s), 600))

    figs = {
        "cvd": (fig_cvd, {}),
        "ofi": (fig_ofi, {}),
        "vpin": (fig_vpin, {}),
        "micro": (lambda ss, reveal=1.0: fig_micro(ss, reveal, mwin), {}),
    }
    want = [x for x in (a.only.split(",") if a.only else figs) if x in figs]
    rev = eased(a.frames)
    for name in want:
        fn, _ = figs[name]
        print(f"[{name}]")
        if do_static:
            write_static(a.out, name, fn(s, 1.0))
        if do_anim:
            animate(a.out, name, [fn(s, r) for r in rev], a.fps)
    print("done.")


if __name__ == "__main__":
    main()
