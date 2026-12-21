//! The `tui` subcommand (operator, interactive): launch the terminal cockpit for manual execution.
//! The composition root builds the hyperliquid-backed [`HlVenue`] and hands it to the UI crate,
//! which knows nothing about the exchange. `--mock` runs the cockpit offline against canned data.

use std::sync::Arc;

use tui::MockVenue;

use crate::app_error::AppError;
use crate::cli_args::CliArgs;
use crate::mode::hl_venue::HlVenue;
use crate::session::Session;

/// `navier tui [testnet|mainnet] [--mock]`.
pub(crate) struct Tui;

impl Tui {
    pub(crate) async fn run(mut args: CliArgs) -> Result<(), AppError> {
        let session = Session::new(args.network());
        if args.has("--mock") {
            return Ok(tui::App::new(Arc::new(MockVenue::new())).run().await?);
        }
        let venue = HlVenue::connect(session).await?;
        Ok(tui::App::new(Arc::new(venue)).run().await?)
    }
}
