#!/usr/bin/env bash
# Capture a read-only mainnet session for calibration.
#
# Hits Hyperliquid's PUBLIC WS feed only — no account, no keys, no signing (well inside the
# BUILD.md stop line: "read-only live smokes are fine; nothing that signs or sends"). Records
# the normalized event stream to a tier-1 journal; feed that to calibration.
#
# Usage:  bash research/capture.sh [seconds]      # default 300s (5 min)
set -euo pipefail

secs="${1:-300}"
out="data/journal/session-$(date -u +%Y%m%dT%H%M%SZ).journal"
mkdir -p "$(dirname "$out")"

echo "recording mainnet (read-only public feed) → $out for ${secs}s …"
cargo run --release -p app -- record "$out" "$secs"

echo
echo "captured: $out"
echo "next:"
echo "  cargo run -p app -- signals $out /tmp/sig.csv                       # recorded Rust signal output"
echo "  cargo run -p research -- calibrate $out /tmp/sig.csv                # fit the SIGNALS §10 priors"
echo "  cargo run -p research -- transcode $out data/lake --assets BTC,ETH,SOL  # optional: → Parquet lake"
