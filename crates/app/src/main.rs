//! The `navier` binary: telemetry, then the [`Cli`].

use app::{AppError, Cli};

#[tokio::main]
async fn main() -> Result<(), AppError> {
    // Logs go to stderr so stdout stays clean for data; the guard lives for the process.
    let telemetry = vitals::Guard::init(vitals::Config::logs_only());
    Cli::from_env().run().await.map(|()| drop(telemetry))
}
