//! `research` — offline calibration / transcode / VPIN tooling over recorded data. Reads the
//! tier-1 journal and the `navier signals` CSV, never the venue.

use std::io::Write;
use std::process::ExitCode;

use research::Cli;

fn main() -> ExitCode {
    let cli = Cli::new(std::env::args().skip(1));
    match cli.run(&mut std::io::stdout().lock(), &mut std::io::stderr().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            // Nothing is left to report a failed write of the error itself to.
            let _ = writeln!(std::io::stderr(), "error: {e}");
            ExitCode::FAILURE
        }
    }
}
