//! `navier-research` — offline calibration / transcode / VPIN tooling over recorded data.
//!
//! The Rust research layer (ADR-0003): reads the tier-1 journal and the signal-output CSV
//! `navier signals` emits — never the venue. Its heavy columnar/DB deps live here, off the
//! live path. Arg dispatch mirrors the `navier` binary (`app/src/main.rs`).

use std::path::Path;

use anyhow::Result;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("calibrate") => match args.next() {
            Some(journal) => calibrate(journal, args.next()),
            None => usage(),
        },
        Some("transcode") => match (args.next(), args.next()) {
            (Some(journal), Some(lake)) => transcode(journal, lake, args.collect()),
            _ => usage(),
        },
        Some("scan") => match (args.next(), args.next()) {
            (Some(lake), Some(stream)) => scan(lake, stream, args.next(), args.next()),
            _ => usage(),
        },
        Some("vpin") => vpin(args.collect()),
        Some("microprice") => match args.next() {
            Some(signals) => microprice(signals),
            None => usage(),
        },
        _ => usage(),
    }
}

/// `calibrate <file.journal> [signals.csv]` — fit the SIGNALS §10 priors and print the report
/// as JSON. With a signals CSV, append the OFI price-impact slope `β` (§4.4).
fn calibrate(journal: String, signals: Option<String>) -> Result<()> {
    let recs = research::load(&journal)?;
    let mut report = research::calibrate(&recs);
    if let Some(signals) = signals {
        let samples = research::read_signals(&signals)?;
        if let Some(report) = report.as_object_mut() {
            let fits = research::ofi_impact_value(&samples, research::OFI_WINDOW_SECS);
            report.insert("ofi_impact".into(), fits);
        }
    }
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

/// `transcode <file.journal> <lake_dir> [--assets BTC,ETH,SOL]` — journal → Parquet lake.
fn transcode(journal: String, lake: String, rest: Vec<String>) -> Result<()> {
    let symbols: Vec<String> = rest
        .iter()
        .position(|a| a == "--assets")
        .and_then(|i| rest.get(i + 1))
        .map(|v| v.split(',').map(str::to_string).collect())
        .unwrap_or_default();
    let records = research::load(&journal)?;
    let parts = research::transcode(&records, Path::new(&lake), &symbols)?;
    println!("{journal} → {lake}: {parts} part files");
    Ok(())
}

/// `scan <lake_dir> <stream> [asset] [dt]` — collect a lazy scan over the lake and print it.
fn scan(lake: String, stream: String, asset: Option<String>, dt: Option<String>) -> Result<()> {
    let frame =
        research::scan(Path::new(&lake), &stream, asset.as_deref(), dt.as_deref())?.collect()?;
    println!("{} rows\n{frame}", frame.height());
    Ok(())
}

/// `vpin [dates…]` — refit the VPIN buckets from Reservoir S3 fills (default: the v4 week).
fn vpin(args: Vec<String>) -> Result<()> {
    let dates: Vec<&str> = if args.is_empty() {
        research::DEFAULT_WEEK.to_vec()
    } else {
        args.iter().map(String::as_str).collect()
    };
    println!("{}", serde_json::to_string_pretty(&research::fit(&dates)?)?);
    Ok(())
}

/// `microprice <signals.csv>` — forward-drift validation of the microprice adjustment (§2.3).
fn microprice(signals: String) -> Result<()> {
    let cols = research::microprice::load(&signals)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&research::microprice::report(&cols))?
    );
    Ok(())
}

fn usage() -> Result<()> {
    eprintln!(
        "navier-research {} — usage:\n  \
         navier-research calibrate <file.journal> [signals.csv]   fit SIGNALS §10 priors → JSON report\n  \
         navier-research transcode <file.journal> <lake> [--assets BTC,ETH,SOL]   journal → Parquet lake\n  \
         navier-research scan <lake> <stream> [asset] [dt]        collect + print a lazy lake scan\n  \
         navier-research vpin [YYYY-MM-DD …]                      refit VPIN buckets from Reservoir S3 (default v4 week)\n  \
         navier-research microprice <signals.csv>                 forward-drift validation of g(I,S) (§2.3)",
        env!("CARGO_PKG_VERSION")
    );
    Ok(())
}
