"""Microprice calibration: validate the substrate's microprice adjustment against realized forward
mid drift (SIGNALS §2.3).

The substrate anchors quotes on the microprice `= mid + g(I,S)` — today the weighted-mid adjustment
`g_wmid = (I−0.5)·S`, i.e. exactly `microprice − mid` in a recorded signal CSV. The micro-price
(Stoikov 2017) is the limit `lim_{τ→∞} E[mid_{t+τ} − mid_t | state]`. So the calibration question is
empirical: does the realized forward drift `ΔM` converge to our adjustment `g_sub = microprice − mid`,
per imbalance bin and horizon?

  - ΔM(long horizon) ≈ g_sub, same sign, monotonic in imbalance ⇒ the anchor is well-calibrated.
  - ΔM systematically below g_sub ⇒ weighted-mid overshoots; the data wants a fitted g-table
    (the Stoikov absorbing-Markov-chain estimate is the principled infinite-horizon refinement).

Pure stdlib over a `navier signals` / `archive-signals` CSV (the `array` module keeps the per-asset
series compact). Run:  python3 research/microprice.py <signals.csv>
"""

from __future__ import annotations

import array
import csv
import statistics
import sys

NS_PER_SEC = 1_000_000_000
HORIZONS_S = (1, 10, 60)  # forward windows to watch ΔM converge toward g_sub
N_BINS = 10  # imbalance bins over [0, 1]


def load(path: str) -> dict:
    """Per-asset compact columns: (t_mono ns, mid, imbalance, g_sub = microprice − mid)."""
    cols: dict[str, tuple] = {}
    with open(path, newline="") as fh:
        reader = csv.reader(fh)
        next(reader)  # header: t_mono,asset,best_bid,best_ask,mid,spread,imbalance,microprice,...
        for row in reader:
            mid, imb, micro = row[4], row[6], row[7]
            if not mid or not imb or not micro:
                continue
            m, mi = float(mid), float(micro)
            c = cols.setdefault(
                row[1],
                (array.array("q"), array.array("d"), array.array("d"), array.array("d")),
            )
            c[0].append(int(row[0]))
            c[1].append(m)
            c[2].append(float(imb))
            c[3].append(mi - m)  # g_sub: the substrate's current adjustment
    return cols


def fit_asset(t, mid, imb, gsub, horizons_ns: list[int]) -> dict:
    """One forward sweep: per imbalance bin, mean g_sub and mean realized ΔM at each horizon."""
    n = len(t)
    gs = [[0.0, 0] for _ in range(N_BINS)]  # [sum g_sub, count]
    dM = [[[0.0, 0] for _ in range(N_BINS)] for _ in horizons_ns]  # [sum ΔM, count] per horizon
    js = [0] * len(horizons_ns)  # forward pointers, non-decreasing in i
    for i in range(n):
        b = min(int(imb[i] * N_BINS), N_BINS - 1)
        gs[b][0] += gsub[i]
        gs[b][1] += 1
        for h, hz in enumerate(horizons_ns):
            j = js[h] if js[h] > i else i
            while j < n and t[j] - t[i] < hz:
                j += 1
            js[h] = j
            if j < n:
                dM[h][b][0] += mid[j] - mid[i]
                dM[h][b][1] += 1
    return {"gs": gs, "dM": dM}


def _mean(pair: list) -> float | None:
    return pair[0] / pair[1] if pair[1] else None


def report(cols: dict) -> dict:
    horizons_ns = [s * NS_PER_SEC for s in HORIZONS_S]
    out: dict[str, dict] = {}
    for asset, (t, mid, imb, gsub) in sorted(cols.items()):
        fit = fit_asset(t, mid, imb, gsub, horizons_ns)
        bins = []
        for b in range(N_BINS):
            bins.append(
                {
                    "imbalance": round((b + 0.5) / N_BINS, 3),
                    "g_sub": _mean(fit["gs"][b]),
                    "dM": [_mean(fit["dM"][h][b]) for h in range(len(horizons_ns))],
                    "n": fit["gs"][b][1],
                }
            )
        # Shape + scale vs the longest horizon: correlation across bins and the ΔM/g_sub ratio.
        gsv = [r["g_sub"] for r in bins if r["g_sub"] is not None and r["dM"][-1] is not None]
        dlv = [r["dM"][-1] for r in bins if r["g_sub"] is not None and r["dM"][-1] is not None]
        corr = statistics.correlation(gsv, dlv) if len(gsv) >= 3 else None
        ratios = [d / g for g, d in zip(gsv, dlv) if abs(g) > 1e-9]
        out[asset] = {
            "bins": bins,
            "shape_corr_gsub_vs_dM_long": round(corr, 4) if corr is not None else None,
            "scale_ratio_dM_long_over_gsub": round(statistics.fmean(ratios), 3) if ratios else None,
        }
    return out


def main(path: str) -> None:
    rep = report(load(path))
    for asset, r in rep.items():
        print(f"\nasset {asset}: shape corr={r['shape_corr_gsub_vs_dM_long']}  "
              f"scale ΔM(60s)/g_sub={r['scale_ratio_dM_long_over_gsub']}")
        print(f"  {'I':>5} {'g_sub':>10} " + " ".join(f"ΔM({s}s)".rjust(10) for s in HORIZONS_S) + f" {'n':>9}")
        for row in r["bins"]:
            dm = " ".join(f"{x:>10.4f}" if x is not None else f"{'—':>10}" for x in row["dM"])
            gs = f"{row['g_sub']:>10.4f}" if row["g_sub"] is not None else f"{'—':>10}"
            print(f"  {row['imbalance']:>5} {gs} {dm} {row['n']:>9}")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: python3 microprice.py <signals.csv>")
    main(sys.argv[1])
