#!/usr/bin/env python3
"""Advisory audit of CONVENTIONS §10 "one file, one type".

The rule: each struct/enum/trait/union lives in its own module named the
snake_case of the type. A private helper bound solely to one public type may
co-locate with it (the HL wire-DTO / config-section pattern). So the lintable
invariant is: **at most one externally-visible (`pub`/`pub(crate)`/`pub(super)`)
top-level type per file** — extra types in a file must be private helpers.

Warn-only by design: prints offenders and the count, always exits 0. It surfaces
drift at review without an allowlist treadmill (sanctioned exceptions — group-leaf
role naming per §10, private helpers — are not flagged at all).

Run: python3 scripts/one_type_per_file.py
"""

import os
import re
import sys

TYPEDEF = re.compile(
    r"^(?P<vis>pub(?:\([^)]*\))?\s+)?(?:struct|enum|trait|union)\s+([A-Za-z_][A-Za-z0-9_]*)"
)
TOC = {"lib.rs", "mod.rs", "main.rs"}


def visible(vis: str) -> bool:
    # `pub`, `pub(crate)`, `pub(super)` are externally visible; `pub(self)` / None are not.
    return bool(vis) and "pub(self)" not in vis


def scan(path: str):
    """Top-level type defs in `path` as (name, is_visible), tracking brace depth."""
    out, depth = [], 0
    with open(path) as f:
        for line in f:
            m = TYPEDEF.match(line)
            if m and depth == 0:
                out.append((m.group(2), visible(m.group("vis") or "")))
            depth = max(0, depth + line.count("{") - line.count("}"))
    return out


def main() -> int:
    root = os.path.join(os.path.dirname(__file__), os.pardir, "crates")
    offenders = []
    for dirpath, _, files in os.walk(root):
        if f"{os.sep}tests" in dirpath or dirpath.endswith(f"{os.sep}tests"):
            continue
        for name in files:
            if not name.endswith(".rs") or name in TOC:
                continue
            fp = os.path.join(dirpath, name)
            vis = [n for n, v in scan(fp) if v]
            if len(vis) > 1:
                rel = os.path.relpath(fp, os.path.join(root, os.pardir))
                offenders.append((rel, vis))

    if not offenders:
        print("one-type-per-file: clean — no file has >1 externally-visible type.")
        return 0

    print(f"one-type-per-file (advisory, CONVENTIONS §10): {len(offenders)} file(s)")
    print("each holds >1 externally-visible type — consider splitting:\n")
    for rel, vis in sorted(offenders):
        print(f"  {rel}: {', '.join(vis)}")
    print("\n(advisory only — exit 0; private helpers and group-leaf names are not flagged)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
