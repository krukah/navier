use std::sync::Mutex;
use std::sync::OnceLock;

use opentelemetry::KeyValue;
use opentelemetry::trace::TracerProvider as _;
use opentelemetry_otlp::SpanExporter;
use opentelemetry_otlp::WithExportConfig;
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::runtime;
use opentelemetry_sdk::trace::TracerProvider as SdkTracerProvider;
use tracing::Subscriber;
use tracing_opentelemetry::OpenTelemetryLayer;
use tracing_subscriber::registry::LookupSpan;

/// The installed provider, held so [`Otlp::flush`] can shut it down (flushing buffered spans).
static PROVIDER: OnceLock<Mutex<Option<SdkTracerProvider>>> = OnceLock::new();

/// The OTLP traces seam, spans only: on when `OTEL_EXPORTER_OTLP_ENDPOINT` is set, shipping over
/// OTLP/gRPC with a batch processor on the tokio runtime and `service.name = navier`; off
/// otherwise, like `NAVIER_METRICS_ADDR`. One binary for local and prod.
pub(crate) struct Otlp;

impl Otlp {
    /// The span layer to compose into the subscriber, stashing the provider for [`Otlp::flush`].
    /// `None` leaves tracing untouched: traces are off, or there is no tokio runtime to batch on.
    pub(crate) fn layer<S>() -> Option<OpenTelemetryLayer<S, opentelemetry_sdk::trace::Tracer>>
    where
        S: Subscriber + for<'span> LookupSpan<'span>,
    {
        let endpoint = std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT").ok()?;
        if tokio::runtime::Handle::try_current().is_err() {
            tracing::warn!(%endpoint, "OTEL endpoint set but no tokio runtime — traces disabled");
            return None;
        }
        let exporter = match SpanExporter::builder().with_tonic().with_endpoint(endpoint).build() {
            Ok(exporter) => exporter,
            Err(error) => {
                tracing::warn!(%error, "otlp span exporter failed to build — traces disabled");
                return None;
            }
        };
        let provider = SdkTracerProvider::builder()
            .with_batch_exporter(exporter, runtime::Tokio)
            .with_resource(Resource::new([KeyValue::new("service.name", "navier")]))
            .build();
        let tracer = provider.tracer("navier");
        let _ = PROVIDER
            .get_or_init(|| Mutex::new(None))
            .lock()
            .map(|mut slot| *slot = Some(provider));
        Some(tracing_opentelemetry::layer().with_tracer(tracer))
    }

    /// Flush buffered spans on shutdown by shutting the provider down. Called from `Guard::drop`.
    pub(crate) fn flush() {
        if let Some(provider) = PROVIDER.get().and_then(|m| m.lock().ok()?.take())
            && let Err(error) = provider.shutdown()
        {
            tracing::warn!(%error, "otlp tracer provider shutdown failed");
        }
    }
}
