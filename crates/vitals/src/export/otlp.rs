//! The reserved OTLP span/metric seam (feature `otlp`) — see `docs/OBSERVABILITY.md`
//! "Deferred: AWS".
//!
//! navier exports metrics over a Prometheus scrape endpoint today (CONVENTIONS §5). When we
//! move to AWS (AMP for metrics, Tempo for traces), the same `tracing`/`metrics` call sites
//! stay put; only this seam changes — it attaches an OpenTelemetry layer that ships over OTLP
//! to a collector at `OTEL_EXPORTER_OTLP_ENDPOINT`, exactly as `rbp/crates/telemetry` does.
//!
//! It is a **documented stub** for now: enabling the feature wires the call sites
//! ([`crate::init`] → [`attach`], [`crate::Guard`] drop → [`flush`]) without pulling the heavy
//! `opentelemetry` + `tonic` dependency tree before the seam is actually built (ADR-0004 SKETCH
//! discipline). Implement here, mirroring rbp's `install_meter`, when AWS lands (Phase 4).

/// Attach the OTLP exporter layer. Stub: logs that the seam is reserved-but-unwired.
pub(crate) fn attach() {
    tracing::warn!(
        "vitals `otlp` feature is enabled but the OTLP seam is not yet wired — \
         falling back to the Prometheus exporter; see docs/OBSERVABILITY.md and mirror \
         rbp/crates/telemetry when AWS lands"
    );
}

/// Flush buffered OTLP exporters on shutdown. Stub: no-op until the seam is wired.
pub(crate) fn flush() {}
