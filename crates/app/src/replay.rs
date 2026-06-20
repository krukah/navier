//! The `replay` subcommand: read a journal back, decoding every frame to confirm it round-trips,
//! and print a per-kind tally. The read half of the record→read loop (and the seed of sim replay).

use std::io::BufReader;

use anyhow::{Result, bail};
use record::{AssetCtxRecord, BboRecord, JournalReader, L2SnapshotRecord, TradeRecord, kind};

/// Read the journal at `path`, decoding every frame, and print a per-kind tally.
pub(crate) fn run(path: String) -> Result<()> {
    let (header, mut reader) = JournalReader::open(BufReader::new(std::fs::File::open(&path)?))?;
    let (mut snapshots, mut bbos, mut trades, mut ctxs, mut other) = (0u64, 0u64, 0u64, 0u64, 0u64);
    while let Some(frame) = reader.next_frame()? {
        let ok = match frame.tag() {
            kind::L2_SNAPSHOT => {
                snapshots += 1;
                L2SnapshotRecord::decode(frame.payload()).is_some()
            }
            kind::BBO => {
                bbos += 1;
                BboRecord::decode(frame.payload()).is_some()
            }
            kind::TRADE => {
                trades += 1;
                TradeRecord::decode(frame.payload()).is_some()
            }
            kind::ASSET_CTX => {
                ctxs += 1;
                AssetCtxRecord::decode(frame.payload()).is_some()
            }
            _ => {
                other += 1;
                true
            }
        };
        if !ok {
            bail!(
                "frame (tag {}) failed to decode — journal corrupt or format drift",
                frame.tag()
            );
        }
    }
    println!(
        "journal v{} — {snapshots} snapshots, {bbos} bbo, {trades} trades, {ctxs} asset-ctx, {other} other (all decoded)",
        header.version()
    );
    Ok(())
}
