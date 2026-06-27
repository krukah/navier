//! The OTLP traces seam — see `docs/OBSERVABILITY.md` and ADR-0008.
//!
//! navier exports metrics over a Prometheus scrape endpoint (CONVENTIONS §5); that stays put.
//! This seam is **traces only**, toggled at runtime: when `OTEL_EXPORTER_OTLP_ENDPOINT` is
//! set, [`layer`] builds an OpenTelemetry `tracing` layer that ships spans over OTLP/gRPC
//! (tonic) to that collector, with a batch span processor on the tokio runtime and
//! `service.name = navier`; when it is unset (or no tokio runtime is running), [`layer`]
//! returns `None` and tracing is unaffected — the same off-by-default shape as
//! `NAVIER_METRICS_ADDR`. One binary local and prod; only the substrate behind the endpoint
//! swaps (local Tempo, AWS X-Ray/AMP).
//!
//! The single-subscriber constraint means the layer must be composed **into** the subscriber
//! at build time ([`crate::logs`]), not bolted on after. So [`layer`] returns the layer to
//! compose and stashes the provider for [`flush`] to shut down on guard drop.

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

/// The installed provider, held so [`flush`] can shut it down (flushing buffered spans).
static PROVIDER: OnceLock<Mutex<Option<SdkTracerProvider>>> = OnceLock::new();

/// Build the OpenTelemetry `tracing` layer to compose into the subscriber, exporting spans
/// over OTLP/gRPC to `OTEL_EXPORTER_OTLP_ENDPOINT`. Returns `None` — leaving tracing
/// untouched — when that variable is unset (traces off) or no tokio runtime is running (the
/// batch span processor needs one; offline subcommands run logs-only without a runtime).
/// Stashes the provider for [`flush`].
pub(crate) fn layer<S>() -> Option<OpenTelemetryLayer<S, opentelemetry_sdk::trace::Tracer>>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    let endpoint = std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT").ok()?;
    if tokio::runtime::Handle::try_current().is_err() {
        tracing::warn!(%endpoint, "OTEL endpoint set but no tokio runtime — traces disabled");
        return None;
    }
    let exporter = match SpanExporter::builder()
        .with_tonic()
        .with_endpoint(endpoint)
        .build()
    {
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
