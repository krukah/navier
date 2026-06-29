//! The metric catalog — one typed helper per CONVENTIONS §5 mandatory surface.
//!
//! This module is the **single source of truth** for metric names and labels. Emitting
//! crates call these helpers, never `metrics::counter!("...")` with a raw string, so a typo
//! can't mint a phantom series and per-request identifiers can't sneak into a label and blow
//! up cardinality. It is navier's analogue of rbp's central `Handles` registry, expressed
//! over the `metrics`-rs facade navier chose (CONVENTIONS §5).
//!
//! All names are `navier_`-prefixed. When no recorder is installed (offline subcommands,
//! tests) every helper is a silent no-op — emission only flows once [`crate::serve`] (or the
//! `otlp` seam) has installed the global recorder.
//!
//! Phase note: the connectivity/feed/hot-loop surfaces are emitted today (Phase 1); the
//! order-path surfaces (schedule-cancel, rate-limit, OMS, risk, kill-switch) have their
//! helpers defined here now but are called when those code paths land (Phase 3+).

use metrics::counter;
use metrics::gauge;

// ───────────────────────── hot loop (published by the Drain, RUNTIME §10) ─────────────────

/// Set the hot-loop per-iteration latency at `quantile` (e.g. 0.5/0.99/0.999) to `ns`. The
/// [`crate::Drain`] computes these from HDR histograms so the tail is true, not an average.
pub fn hot_loop_latency(quantile: f64, ns: u64) {
    gauge!("navier_hot_loop_latency_ns", "quantile" => format!("{quantile}")).set(ns as f64);
}

/// Set the high-water-mark occupancy of a hot ring (`ring` = `"ingress"`/`"egress"`) — the
/// early warning for the §7 backpressure policy.
pub fn ring_occupancy(ring: &'static str, depth: u64) {
    gauge!("navier_ring_occupancy", "ring" => ring).set(depth as f64);
}

/// Count one overflow of a hot ring (`ring` = `"ingress"`/`"egress"`) — a backpressure event
/// that the §7 policy must have handled (coalesce / hard-fault), never a silent drop.
pub fn ring_overflow(ring: &'static str) {
    counter!("navier_ring_overflow_total", "ring" => ring).increment(1);
}

/// Set the mean number of events drained per spin-loop iteration (batch size).
pub fn batch_size(mean: f64) {
    gauge!("navier_batch_size_mean").set(mean);
}

// ───────────────────────── Feed Connectivity (Phase 1) ─────────────────────────────────

/// Count one successful WS connect.
pub fn ws_connect() {
    counter!("navier_ws_connects_total").increment(1);
}

/// Count one WS disconnect (session ended, clean or errored).
pub fn ws_disconnect() {
    counter!("navier_ws_disconnects_total").increment(1);
}

/// Count one WS reconnect attempt (a retry after a disconnect).
pub fn ws_reconnect() {
    counter!("navier_ws_reconnects_total").increment(1);
}

/// Count one normalized market-data event of `kind` (`"book"`/`"bbo"`/`"trades"`/
/// `"asset_ctx"`) — the feed throughput, by channel.
pub fn feed_event(kind: &'static str) {
    counter!("navier_feed_events_total", "kind" => kind).increment(1);
}

/// Count one event written to the recorder journal.
pub fn recorded_event() {
    counter!("navier_recorded_events_total").increment(1);
}

// ───────────────────────── market data (control plane, the BBO feed) ───────────────────────

/// Publish top-of-book for `coin` from the normalized `bbo` frame: per-side touch prices plus
/// the derived mid and relative spread. Control-plane only — emitted where the reader normalizes
/// the frame, never from the spin loop, so the §5.2 hot-path discipline is untouched. The `f64`
/// is a telemetry value, not an order-path price (§5.1): it never round-trips into a quote. Each
/// gauge is set only when its side is present; mid/spread need both. Bounded `{coin}` cardinality
/// over the configured universe, like [`position`].
pub fn bbo(coin: &str, bid: Option<f64>, ask: Option<f64>) {
    if let Some(bid) = bid {
        gauge!("navier_bbo_bid_px", "coin" => coin.to_string()).set(bid);
    }
    if let Some(ask) = ask {
        gauge!("navier_bbo_ask_px", "coin" => coin.to_string()).set(ask);
    }
    if let (Some(bid), Some(ask)) = (bid, ask) {
        let mid = (bid + ask) / 2.0;
        gauge!("navier_bbo_mid_px", "coin" => coin.to_string()).set(mid);
        gauge!("navier_bbo_spread_bps", "coin" => coin.to_string()).set((ask - bid) / mid * 1e4);
    }
}

// ───────────────────────── order path (Phase 3 — defined now, called later) ───────────────

/// Count one `scheduleCancel` dead-man's-switch refresh.
pub fn schedule_cancel_refresh() {
    counter!("navier_schedule_cancel_refresh_total").increment(1);
}

/// Count one `scheduleCancel` fire (the dead-man's switch actually triggered at the venue).
pub fn schedule_cancel_fire() {
    counter!("navier_schedule_cancel_fire_total").increment(1);
}

/// Set the currently-consumed rate-limit IP weight (cap 1200/min; HYPERLIQUID §rate-limits).
pub fn rate_limit_used(weight: u64) {
    gauge!("navier_rate_limit_weight_used").set(weight as f64);
}

/// Count an OMS reconcile delta of `kind` (believed-vs-venue divergence the reconciler fixed).
pub fn oms_reconcile(kind: &'static str, delta: u64) {
    counter!("navier_oms_reconcile_delta_total", "kind" => kind).increment(delta);
}

/// Count one risk veto (a target level the gate refused outright).
pub fn risk_veto() {
    counter!("navier_risk_veto_total").increment(1);
}

/// Count one risk clamp (a level the gate pulled back to a limit).
pub fn risk_clamp() {
    counter!("navier_risk_clamp_total").increment(1);
}

/// Count one risk scale (a target the gate scaled down to fit a budget).
pub fn risk_scale() {
    counter!("navier_risk_scale_total").increment(1);
}

/// Set the kill-switch / connectivity state as a numeric code (0 = normal, 1 = widen,
/// 2 = halt) — the single most operationally important gauge once live (RISK §kill-switch).
pub fn kill_switch_state(state: u64) {
    gauge!("navier_kill_switch_state").set(state as f64);
}

// ───────────────────────── trading activity (control plane, live `trade` loop) ─────────────

/// Count one of our fills on `side` (`"bid"`/`"ask"`) and add its `notional` (USDC) to the
/// cumulative traded-volume counter — which also tracks progress toward HL's $1M `scheduleCancel`
/// unlock (HYPERLIQUID §10).
pub fn fill(side: &'static str, notional: f64) {
    counter!("navier_fills_total", "side" => side).increment(1);
    counter!("navier_fill_notional_usdc_total").increment(notional as u64);
}

/// Add one fill's `fee` (USDC, signed: positive = fee paid, negative = maker rebate) to the
/// cumulative fees gauge. A gauge (not a counter) so rebates net it down; accumulates from zero at
/// process start, like a running total. Sign follows the venue verbatim (TODO-VERIFY HL §7).
pub fn fee_paid(usdc: f64) {
    gauge!("navier_fees_paid_usdc").increment(usdc);
}

/// Count one order the venue accepted to rest.
pub fn order_resting() {
    counter!("navier_orders_resting_total").increment(1);
}

/// Count one order the venue rejected.
pub fn order_rejected() {
    counter!("navier_orders_rejected_total").increment(1);
}

/// Set account value (USDC) from the live trader's periodic clearinghouse poll.
pub fn account_value(usdc: f64) {
    gauge!("navier_account_value_usdc").set(usdc);
}

/// Set withdrawable margin (USDC).
pub fn withdrawable(usdc: f64) {
    gauge!("navier_withdrawable_usdc").set(usdc);
}

/// Set the signed position size (`szi`) for `coin`.
pub fn position(coin: &str, szi: f64) {
    gauge!("navier_position_szi", "coin" => coin.to_string()).set(szi);
}

/// Set unrealized PnL (USDC) for `coin`.
pub fn unrealized_pnl(coin: &str, usdc: f64) {
    gauge!("navier_unrealized_pnl_usdc", "coin" => coin.to_string()).set(usdc);
}

/// Set cumulative realized (closed) PnL (USDC), summed from the venue's `userFills`. Venue-derived,
/// so it survives a process restart (unlike a process-local counter).
pub fn realized_pnl(usdc: f64) {
    gauge!("navier_realized_pnl_usdc").set(usdc);
}

/// Set cumulative fees paid (USDC, signed: negative = net rebate), summed from the venue's
/// `userFills`. Venue-derived and restart-proof.
pub fn fees(usdc: f64) {
    gauge!("navier_fees_usdc").set(usdc);
}

/// Set cumulative traded notional (USDC), summed from the venue's `userFills`. Venue-derived and
/// restart-proof.
pub fn traded_volume(usdc: f64) {
    gauge!("navier_traded_volume_usdc").set(usdc);
}

/// Set maintenance-margin health `maintenance_margin / account_value`. Liquidation at `1.0`; the
/// single account-level number to watch (see RISK.md §3.3).
pub fn margin_ratio(ratio: f64) {
    gauge!("navier_margin_ratio").set(ratio);
}

/// Set effective account leverage `total_ntl_pos / account_value` — what actually governs
/// liquidation distance on a cross account, distinct from the per-asset leverage *setting*.
pub fn effective_leverage(x: f64) {
    gauge!("navier_effective_leverage").set(x);
}

/// Set cross maintenance margin used (USDC).
pub fn maintenance_margin(usdc: f64) {
    gauge!("navier_maintenance_margin_usdc").set(usdc);
}

/// Set the venue-computed liquidation price for `coin`.
pub fn liquidation_px(coin: &str, px: f64) {
    gauge!("navier_liquidation_px", "coin" => coin.to_string()).set(px);
}

/// Set fractional mark→liquidation distance (`|liq − mark| / mark`) for `coin`.
pub fn liquidation_distance(coin: &str, frac: f64) {
    gauge!("navier_liquidation_distance", "coin" => coin.to_string()).set(frac);
}

/// Set position notional at mark (USDC) for `coin`.
pub fn position_notional(coin: &str, usdc: f64) {
    gauge!("navier_position_notional_usdc", "coin" => coin.to_string()).set(usdc);
}

/// Count one failed `clearinghouseState` poll — the account gauges go stale on these (a run of them
/// is what makes uPnL/value snap to zero on the dashboard).
pub fn account_poll_error() {
    counter!("navier_account_poll_errors_total").increment(1);
}

/// Set the margin-guard posture as a severity level (0 Normal, 1 Widen, 2 Halt, 3 Kill) — the
/// account-global liquidation guard's verdict from the latest margin summary (RISK §3.3).
pub fn margin_posture(severity: u8) {
    gauge!("navier_margin_posture").set(severity as f64);
}

/// Set the engine's believed signed inventory (`szi`) for `coin` — the value pushed onto the
/// feedback ring from the `clearinghouseState` poll. Grafana plots it against `navier_position_szi`
/// (the venue gauge) so engine-vs-venue inventory agreement is visible (MM_SKEW_HANDOFF Feature A).
pub fn engine_inventory(coin: &str, szi: f64) {
    gauge!("navier_engine_inventory_szi", "coin" => coin.to_string()).set(szi);
}
