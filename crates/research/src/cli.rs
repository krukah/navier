//! The `research` command line: subcommand dispatch over the calibration, lake, Reservoir,
//! microprice and viz entry points. Arg dispatch mirrors the `navier` binary.

use std::io::Write;

use crate::ResearchError;
use crate::calibration::{DEFAULT_WEEK, Fit, Micro, OFI_WINDOW_SECS, Reservoir, Sample, Session};
use crate::data::{Lake, Record};
use crate::microprice::Series;
use crate::viz::{Cvd, Figure, Ofi, Renderer, Signals, Vpin};

const USAGE: &str = "usage:
  research calibrate <file.journal> [signals.csv]   fit SIGNALS §10 priors → JSON report
  research transcode <file.journal> <lake> [--assets BTC,ETH,SOL]   journal → Parquet lake
  research scan <lake> <stream> [asset] [dt]        collect + print a lazy lake scan
  research vpin [YYYY-MM-DD …]                      refit VPIN buckets from Reservoir S3 (default v4 week)
  research microprice <signals.csv>                 forward-drift validation of g(I,S) (§2.3)
  research viz <signals.csv> [--asset N] [--out DIR] [--static|--animate] [--only cvd,ofi,vpin,micro]   signal figures → SVG + GIF";

/// The parsed command line: a subcommand and its arguments.
pub struct Cli {
    args: Vec<String>,
}

impl Cli {
    /// The command line from its arguments, program name excluded.
    pub fn new(args: impl IntoIterator<Item = String>) -> Self {
        Self {
            args: args.into_iter().collect(),
        }
    }

    /// Run the subcommand, writing reports to `out` and usage to `err`.
    pub fn run(&self, out: &mut impl Write, err: &mut impl Write) -> Result<(), ResearchError> {
        let mut args = self.args().iter().cloned();
        match args.next().as_deref() {
            Some("calibrate") => match args.next() {
                Some(journal) => Self::calibrate(out, &journal, args.next().as_deref()),
                None => Self::usage(err),
            },
            Some("transcode") => match (args.next(), args.next()) {
                (Some(journal), Some(lake)) => Self::transcode(out, &journal, &lake, &args.collect::<Vec<_>>()),
                _ => Self::usage(err),
            },
            Some("scan") => match (args.next(), args.next()) {
                (Some(lake), Some(stream)) => {
                    Self::scan(out, &lake, &stream, args.next().as_deref(), args.next().as_deref())
                }
                _ => Self::usage(err),
            },
            Some("vpin") => Self::vpin(out, &args.collect::<Vec<_>>()),
            Some("microprice") => match args.next() {
                Some(signals) => Self::microprice(out, &signals),
                None => Self::usage(err),
            },
            Some("viz") => match args.next() {
                Some(signals) => Self::viz(out, &signals, &args.collect::<Vec<_>>()),
                None => Self::usage(err),
            },
            _ => Self::usage(err),
        }
    }

    /// `calibrate <file.journal> [signals.csv]`: the SIGNALS §10 priors as JSON; a signals CSV
    /// adds the OFI price-impact slope `β` (§4.4) and the microprice `g(I)` table.
    fn calibrate(out: &mut impl Write, journal: &str, signals: Option<&str>) -> Result<(), ResearchError> {
        let recs = Record::load(journal)?;
        let mut report = Session::new(&recs).report();
        if let Some(signals) = signals {
            let samples = Sample::read(signals)?;
            let cols = Series::load(signals)?;
            if let Some(report) = report.as_object_mut() {
                report.insert("ofi_impact".into(), Fit::ofi_impact_value(&samples, OFI_WINDOW_SECS));
                report.insert("microprice".into(), Micro::report(&cols));
            }
        }
        writeln!(out, "{}", serde_json::to_string_pretty(&report)?)?;
        Ok(())
    }

    /// `transcode <file.journal> <lake_dir> [--assets BTC,ETH,SOL]`: journal → Parquet lake.
    fn transcode(out: &mut impl Write, journal: &str, lake: &str, rest: &[String]) -> Result<(), ResearchError> {
        let symbols: Vec<String> =
            Self::flag_value(rest, "--assets").map_or_default(|v| v.split(',').map(str::to_string).collect());
        let records = Record::load(journal)?;
        let parts = Lake::new(lake).transcode(&records, &symbols)?;
        writeln!(out, "{journal} → {lake}: {parts} part files")?;
        Ok(())
    }

    /// `scan <lake_dir> <stream> [asset] [dt]`: collect a lazy scan over the lake and print it.
    fn scan(
        out: &mut impl Write,
        lake: &str,
        stream: &str,
        asset: Option<&str>,
        dt: Option<&str>,
    ) -> Result<(), ResearchError> {
        let frame = Lake::new(lake).scan(stream.parse()?, asset, dt)?.collect()?;
        writeln!(out, "{} rows\n{frame}", frame.height())?;
        Ok(())
    }

    /// `vpin [dates…]`: refit the VPIN buckets from Reservoir S3 fills (default: the v4 week).
    fn vpin(out: &mut impl Write, args: &[String]) -> Result<(), ResearchError> {
        let dates: Vec<&str> = if args.is_empty() {
            DEFAULT_WEEK.to_vec()
        } else {
            args.iter().map(String::as_str).collect()
        };
        let report = Reservoir::new(&dates).fit()?;
        writeln!(out, "{}", serde_json::to_string_pretty(&report)?)?;
        Ok(())
    }

    /// `microprice <signals.csv>`: forward-drift validation of the microprice adjustment (§2.3).
    fn microprice(out: &mut impl Write, signals: &str) -> Result<(), ResearchError> {
        let cols = Series::load(signals)?;
        writeln!(out, "{}", serde_json::to_string_pretty(&Series::report(&cols))?)?;
        Ok(())
    }

    /// `viz <signals.csv> [--asset N] [--out DIR] [--static|--animate] [--only …]`: render the
    /// CVD/OFI/VPIN/microprice figures (SVG + animated GIF) from a recorded signal CSV.
    fn viz(out: &mut impl Write, signals: &str, rest: &[String]) -> Result<(), ResearchError> {
        let flag = |name: &str| rest.iter().any(|a| a == name);
        let asset: u32 = Self::flag_value(rest, "--asset").unwrap_or("0").parse()?;
        let dir = Self::flag_value(rest, "--out").unwrap_or("figures");
        let (still, animate) = match (flag("--static"), flag("--animate")) {
            (false, false) => (true, true),
            sa => sa,
        };
        let all = Signals::load(signals)?;
        let data = all.get(&asset.to_string()).ok_or_else(|| ResearchError::MissingAsset {
            asset,
            path: signals.into(),
        })?;
        let figs: [(&str, Box<dyn Figure>); 4] = [
            ("cvd", Box::new(Cvd)),
            ("ofi", Box::new(Ofi)),
            ("vpin", Box::new(Vpin)),
            ("micro", Box::new(crate::viz::Micro)),
        ];
        let want: Vec<&str> = match Self::flag_value(rest, "--only") {
            Some(s) => s.split(',').map(str::trim).collect(),
            None => figs.iter().map(|(n, _)| *n).collect(),
        };
        let renderer = Renderer::new(dir, 80, 18);
        for (name, fig) in &figs {
            if want.contains(name) {
                writeln!(out, "[{name}]")?;
                if still {
                    writeln!(out, "  still    {}", renderer.still(fig.as_ref(), data)?.display())?;
                }
                if animate {
                    writeln!(out, "  animated {}", renderer.animate(fig.as_ref(), data)?.display())?;
                }
            }
        }
        Ok(())
    }

    /// The argument following `name` in `rest`, if both are present.
    fn flag_value<'args>(rest: &'args [String], name: &str) -> Option<&'args str> {
        rest.iter()
            .position(|a| a == name)
            .and_then(|i| rest.get(i + 1))
            .map(String::as_str)
    }

    fn usage(err: &mut impl Write) -> Result<(), ResearchError> {
        writeln!(err, "research {} — {USAGE}", env!("CARGO_PKG_VERSION"))?;
        Ok(())
    }

    const fn args(&self) -> &[String] {
        self.args.as_slice()
    }
}
