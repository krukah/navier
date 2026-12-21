//! The `replay` subcommand: read a journal back, decoding every frame to confirm it round-trips,
//! and print a per-kind tally.

use std::io::{BufReader, Write};
use std::path::PathBuf;

use record::{AssetCtxRecord, BboRecord, JournalReader, L2SnapshotRecord, TradeRecord, kind};

use crate::app_error::AppError;
use crate::cli_args::CliArgs;
use crate::command::Command;

/// `navier replay <file>`.
pub(crate) struct Replay;

impl Replay {
    pub(crate) fn run(args: &CliArgs) -> Result<(), AppError> {
        let [path] = args.exactly(Command::Replay, &[])?;
        let path = PathBuf::from(path);
        let file = std::fs::File::open(&path).map_err(|source| AppError::Read {
            path: path.clone(),
            source,
        })?;
        let (header, mut reader) = JournalReader::open(BufReader::new(file))?;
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
                return Err(AppError::CorruptFrame(frame.tag()));
            }
        }
        writeln!(
            std::io::stdout().lock(),
            "journal v{} — {snapshots} snapshots, {bbos} bbo, {trades} trades, {ctxs} asset-ctx, {other} other (all decoded)",
            header.version()
        )?;
        Ok(())
    }
}
