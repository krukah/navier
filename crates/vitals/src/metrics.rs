//! The metric catalog: the single source of truth for metric names and labels. Emitting crates
//! call these helpers, never a raw `metrics::counter!("...")`, so a typo cannot mint a phantom
//! series and per-request identifiers cannot blow up label cardinality. All names are
//! `navier_`-prefixed; every helper is a silent no-op until a recorder is installed.

use metrics::counter;
use metrics::gauge;

/// The typed metric helpers. Order-path helpers (schedule-cancel, rate-limit, OMS, risk,
/// kill-switch) are defined ahead of the code paths that will call them.
pub struct Metrics;

impl Metrics {
    /// Set hot-loop iteration latency at `quantile`, computed by the [`Drain`](crate::Drain)
    /// from HDR histograms so the tail is true, not an average.
    pub fn hot_loop_latency(quantile: f64, ns: u64) {
        gauge!("navier_hot_loop_latency_ns", "quantile" => format!("{quantile}")).set(Self::level(ns));
    }

    /// Set the high-water occupancy of a hot ring (`"ingress"`/`"egress"`), the backpressure
    /// early warning.
    pub fn ring_occupancy(ring: &'static str, depth: u64) {
        gauge!("navier_ring_occupancy", "ring" => ring).set(Self::level(depth));
    }

    /// Count one overflow of a hot ring, a backpressure event that must have been handled.
    pub fn ring_overflow(ring: &'static str) {
        counter!("navier_ring_overflow_total", "ring" => ring).increment(1);
    }

    /// Set the mean number of events drained per spin-loop iteration.
    pub fn batch_size(mean: f64) {
        gauge!("navier_batch_size_mean").set(mean);
    }

    pub fn ws_connect() {
        counter!("navier_ws_connects_total").increment(1);
    }

    /// Count one WS disconnect, clean or errored.
    pub fn ws_disconnect() {
        counter!("navier_ws_disconnects_total").increment(1);
    }

    /// Count one WS reconnect attempt, a retry after a disconnect.
    pub fn ws_reconnect() {
        counter!("navier_ws_reconnects_total").increment(1);
    }

    /// Count one normalized market-data event of `kind` (`"book"`/`"bbo"`/`"trades"`/...).
    pub fn feed_event(kind: &'static str) {
        counter!("navier_feed_events_total", "kind" => kind).increment(1);
    }

    /// Count one event written to the recorder journal.
    pub fn recorded_event() {
        counter!("navier_recorded_events_total").increment(1);
    }

    /// Publish top-of-book for `coin`: touch prices, mid, and relative spread, each set only when
    /// its sides are present. Emitted where the reader normalizes the frame, never from the spin
    /// loop; the `f64` is telemetry and never round-trips into a quote.
    pub fn bbo(coin: &str, bid: Option<f64>, ask: Option<f64>) {
        if let Some(bid) = bid {
            gauge!("navier_bbo_bid_px", "coin" => coin.to_string()).set(bid);
        }
        if let Some(ask) = ask {
            gauge!("navier_bbo_ask_px", "coin" => coin.to_string()).set(ask);
        }
        if let (Some(bid), Some(ask)) = (bid, ask) {
            let mid = f64::midpoint(bid, ask);
            gauge!("navier_bbo_mid_px", "coin" => coin.to_string()).set(mid);
            gauge!("navier_bbo_spread_bps", "coin" => coin.to_string()).set((ask - bid) / mid * 1e4);
        }
    }

    /// Count one `scheduleCancel` dead-man's-switch refresh.
    pub fn schedule_cancel_refresh() {
        counter!("navier_schedule_cancel_refresh_total").increment(1);
    }

    /// Count one `scheduleCancel` fire: the dead-man's switch triggered at the venue.
    pub fn schedule_cancel_fire() {
        counter!("navier_schedule_cancel_fire_total").increment(1);
    }

    /// Set the consumed rate-limit IP weight (cap 1200/min).
    pub fn rate_limit_used(weight: u64) {
        gauge!("navier_rate_limit_weight_used").set(Self::level(weight));
    }

    /// Count an OMS reconcile delta of `kind`, a believed-vs-venue divergence the reconciler fixed.
    pub fn oms_reconcile(kind: &'static str, delta: u64) {
        counter!("navier_oms_reconcile_delta_total", "kind" => kind).increment(delta);
    }

    pub fn risk_veto() {
        counter!("navier_risk_veto_total").increment(1);
    }

    pub fn risk_clamp() {
        counter!("navier_risk_clamp_total").increment(1);
    }

    pub fn risk_scale() {
        counter!("navier_risk_scale_total").increment(1);
    }

    /// Set the kill-switch state (0 normal, 1 widen, 2 halt), the key gauge once live.
    pub fn kill_switch_state(state: u64) {
        gauge!("navier_kill_switch_state").set(Self::level(state));
    }

    /// Count one of our fills on `side` (`"bid"`/`"ask"`) and add its USDC `notional` to the
    /// traded-volume counter, which tracks progress toward the $1M `scheduleCancel` unlock.
    pub fn fill(side: &'static str, notional: f64) {
        counter!("navier_fills_total", "side" => side).increment(1);
        counter!("navier_fill_notional_usdc_total").increment(Self::whole(notional));
    }

    /// Add one fill's signed fee (positive paid, negative rebate) to a gauge, so rebates net it
    /// down. Accumulates from zero at process start; the sign follows the venue verbatim.
    pub fn fee_paid(usdc: f64) {
        gauge!("navier_fees_paid_usdc").increment(usdc);
    }

    pub fn order_resting() {
        counter!("navier_orders_resting_total").increment(1);
    }

    pub fn order_rejected() {
        counter!("navier_orders_rejected_total").increment(1);
    }

    /// Set account value (USDC) from the live trader's clearinghouse poll.
    pub fn account_value(usdc: f64) {
        gauge!("navier_account_value_usdc").set(usdc);
    }

    pub fn withdrawable(usdc: f64) {
        gauge!("navier_withdrawable_usdc").set(usdc);
    }

    /// Set the signed position size (`szi`) for `coin`.
    pub fn position(coin: &str, szi: f64) {
        gauge!("navier_position_szi", "coin" => coin.to_string()).set(szi);
    }

    pub fn unrealized_pnl(coin: &str, usdc: f64) {
        gauge!("navier_unrealized_pnl_usdc", "coin" => coin.to_string()).set(usdc);
    }

    /// Set realized `PnL` summed from the venue's `userFills`, so it survives a restart.
    pub fn realized_pnl(usdc: f64) {
        gauge!("navier_realized_pnl_usdc").set(usdc);
    }

    /// Set signed fees (negative is a net rebate) summed from the venue's `userFills`.
    pub fn fees(usdc: f64) {
        gauge!("navier_fees_usdc").set(usdc);
    }

    /// Set traded notional summed from the venue's `userFills`.
    pub fn traded_volume(usdc: f64) {
        gauge!("navier_traded_volume_usdc").set(usdc);
    }

    /// Set margin health `maintenance_margin / account_value`; liquidation is at `1.0`.
    pub fn margin_ratio(ratio: f64) {
        gauge!("navier_margin_ratio").set(ratio);
    }

    /// Set effective leverage `total_ntl_pos / account_value`, which governs liquidation distance
    /// on a cross account, unlike the per-asset leverage setting.
    pub fn effective_leverage(x: f64) {
        gauge!("navier_effective_leverage").set(x);
    }

    pub fn maintenance_margin(usdc: f64) {
        gauge!("navier_maintenance_margin_usdc").set(usdc);
    }

    /// Set the venue-computed liquidation price for `coin`.
    pub fn liquidation_px(coin: &str, px: f64) {
        gauge!("navier_liquidation_px", "coin" => coin.to_string()).set(px);
    }

    /// Set the fractional mark→liquidation distance `|liq − mark| / mark` for `coin`.
    pub fn liquidation_distance(coin: &str, frac: f64) {
        gauge!("navier_liquidation_distance", "coin" => coin.to_string()).set(frac);
    }

    pub fn position_notional(coin: &str, usdc: f64) {
        gauge!("navier_position_notional_usdc", "coin" => coin.to_string()).set(usdc);
    }

    /// Count one failed `clearinghouseState` poll; a run of them leaves the account gauges stale.
    pub fn account_poll_error() {
        counter!("navier_account_poll_errors_total").increment(1);
    }

    /// Set the margin guard's posture (0 Normal, 1 Widen, 2 Halt, 3 Kill).
    pub fn margin_posture(severity: u8) {
        gauge!("navier_margin_posture").set(f64::from(severity));
    }

    /// Set the engine's believed signed inventory for `coin`, plotted against
    /// `navier_position_szi` so engine-vs-venue agreement is visible.
    pub fn engine_inventory(coin: &str, szi: f64) {
        gauge!("navier_engine_inventory_szi", "coin" => coin.to_string()).set(szi);
    }

    /// A count or nanosecond reading as a gauge level.
    #[allow(clippy::cast_precision_loss, reason = "gauges are f64; readings sit far below 2^53")]
    fn level(n: u64) -> f64 {
        n as f64
    }

    /// Whole USDC for a counter; the cast saturates, so a negative or NaN notional counts as 0.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "counters take whole units and the float cast saturates"
    )]
    fn whole(usdc: f64) -> u64 {
        usdc as u64
    }
}
