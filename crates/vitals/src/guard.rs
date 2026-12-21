use crate::config::Config;
use crate::export::Otlp;
use crate::export::Prometheus;

/// Telemetry lifetime handle: hold it in `main` for the whole run. Dropping it shuts the OTLP
/// span exporter down to flush buffered spans; Prometheus is pull-based and has nothing to flush.
pub struct Guard {
    _private: (),
}

impl Guard {
    /// Install the `tracing` subscriber (with the OTLP span layer when its endpoint is set) and,
    /// given a metrics address, the Prometheus recorder. Needs a tokio runtime when either
    /// exporter is on, since both spawn a task.
    #[must_use]
    pub fn init(config: Config) -> Self {
        config.format().install();
        if let Some(addr) = config.metrics_addr() {
            Prometheus::serve(addr);
        }
        Self { _private: () }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        Otlp::flush();
    }
}
