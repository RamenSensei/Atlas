// =============================================================================
// crates/observability/src/metrics.rs — predefined metrics
// -----------------------------------------------------------------------------
// All metrics live in one place so dashboards and alerts can pin stable names.
// Naming follows the Prometheus convention `atlas_<domain>_<noun>_<unit>` with
// the unit suffix (`_total`, `_seconds`, `_bytes`, `_ratio`).
//
// Label rule: every label must have a bounded, enumerable value set. Free-form
// dimensions such as `client_id` would cause cardinality explosion and are not
// allowed.
// =============================================================================

use once_cell::sync::Lazy;
use prometheus::{
    register_gauge_with_registry, register_histogram_vec_with_registry,
    register_int_counter_vec_with_registry, register_int_gauge_vec_with_registry, Gauge,
    HistogramOpts, HistogramVec, IntCounterVec, IntGaugeVec, Registry,
};

// =============================================================================
// Global registry
// -----------------------------------------------------------------------------
// Single global Registry, lazily initialised on first access. All metrics
// register here and `/metrics` simply calls `Registry::gather()`.
// =============================================================================

/// Global Prometheus registry.
pub static REGISTRY: Lazy<Registry> = Lazy::new(Registry::new);

// =============================================================================
// Order hot-path metrics
// =============================================================================

/// Total orders submitted to `PlaceOrder` (labelled by symbol and side).
pub static ORDERS_PLACED_TOTAL: Lazy<IntCounterVec> = Lazy::new(|| {
    register_int_counter_vec_with_registry!(
        "atlas_orders_placed_total",
        "Total number of orders submitted to PlaceOrder",
        &["symbol", "side"],
        REGISTRY
    )
    .expect("register orders_placed_total")
});

/// Total fills produced by the matching engine, labelled by symbol.
pub static FILLS_TOTAL: Lazy<IntCounterVec> = Lazy::new(|| {
    register_int_counter_vec_with_registry!(
        "atlas_fills_total",
        "Total number of fills produced by matching engine",
        &["symbol"],
        REGISTRY
    )
    .expect("register fills_total")
});

/// Orders rejected by the risk engine, labelled by rule and reason.
pub static ORDERS_REJECTED_TOTAL: Lazy<IntCounterVec> = Lazy::new(|| {
    register_int_counter_vec_with_registry!(
        "atlas_orders_rejected_total",
        "Total number of orders rejected by risk engine",
        &["rule", "reason"],
        REGISTRY
    )
    .expect("register orders_rejected_total")
});

/// Cancel requests served, labelled by symbol.
pub static ORDERS_CANCELED_TOTAL: Lazy<IntCounterVec> = Lazy::new(|| {
    register_int_counter_vec_with_registry!(
        "atlas_orders_canceled_total",
        "Total number of cancel requests served",
        &["symbol"],
        REGISTRY
    )
    .expect("register orders_canceled_total")
});

// =============================================================================
// Latency histograms
// -----------------------------------------------------------------------------
// Bucket layout covers 1us..100ms with exponential growth. Anything faster
// than 1us is unreachable (the timer syscall itself is slower); anything
// slower than 100ms is unusual for the HFT hot path.
// =============================================================================

/// End-to-end `PlaceOrder` latency in seconds.
pub static ORDER_LATENCY_SECONDS: Lazy<HistogramVec> = Lazy::new(|| {
    register_histogram_vec_with_registry!(
        HistogramOpts::new(
            "atlas_order_latency_seconds",
            "PlaceOrder server-side latency (seconds)"
        )
        // Buckets are expressed in seconds, exponential from 1us to 100ms.
        .buckets(vec![
            0.000_001, // 1us
            0.000_010, // 10us
            0.000_100, // 100us
            0.001,     // 1ms
            0.005,     // 5ms
            0.010,     // 10ms
            0.050,     // 50ms
            0.100,     // 100ms
            0.500,     // 500ms
        ]),
        &["symbol"],
        REGISTRY
    )
    .expect("register order_latency_seconds")
});

/// Distribution of fills produced per `PlaceOrder` call.
///
/// Useful for diagnosing how many levels a single taker walks through.
pub static FILLS_PER_ORDER: Lazy<HistogramVec> = Lazy::new(|| {
    register_histogram_vec_with_registry!(
        HistogramOpts::new(
            "atlas_fills_per_order",
            "Number of fills produced by a single PlaceOrder call"
        )
        .buckets(vec![0.0, 1.0, 2.0, 5.0, 10.0, 50.0, 100.0]),
        &["symbol"],
        REGISTRY
    )
    .expect("register fills_per_order")
});

// =============================================================================
// State gauges
// =============================================================================

/// Kill switch state (1 = active, 0 = inactive).
pub static KILL_SWITCH_ACTIVE: Lazy<IntGaugeVec> = Lazy::new(|| {
    register_int_gauge_vec_with_registry!(
        "atlas_kill_switch_active",
        "1 if global kill switch is active, 0 otherwise",
        &["actor"],
        REGISTRY
    )
    .expect("register kill_switch_active")
});

/// Current best bid price as raw `i64` with `scale=8`. Used to track mid and spread.
pub static BOOK_BEST_BID: Lazy<IntGaugeVec> = Lazy::new(|| {
    register_int_gauge_vec_with_registry!(
        "atlas_book_best_bid_raw",
        "Current best bid price (raw i64 with scale=8)",
        &["symbol"],
        REGISTRY
    )
    .expect("register book_best_bid")
});

/// Current best ask price as raw `i64` with `scale=8`.
pub static BOOK_BEST_ASK: Lazy<IntGaugeVec> = Lazy::new(|| {
    register_int_gauge_vec_with_registry!(
        "atlas_book_best_ask_raw",
        "Current best ask price (raw i64 with scale=8)",
        &["symbol"],
        REGISTRY
    )
    .expect("register book_best_ask")
});

/// Number of price levels per side.
pub static BOOK_LEVEL_COUNT: Lazy<IntGaugeVec> = Lazy::new(|| {
    register_int_gauge_vec_with_registry!(
        "atlas_book_level_count",
        "Current number of price levels per side",
        &["symbol", "side"],
        REGISTRY
    )
    .expect("register book_level_count")
});

// =============================================================================
// Market-data source metrics
// =============================================================================

/// Static metadata for the active market-data source.
pub static MARKET_DATA_SOURCE_INFO: Lazy<IntGaugeVec> = Lazy::new(|| {
    register_int_gauge_vec_with_registry!(
        "atlas_market_data_source_info",
        "Static info for the active market-data source",
        &["symbol", "source", "venue"],
        REGISTRY
    )
    .expect("register market_data_source_info")
});

/// Market-data connection state (1 = connected/active, 0 = disconnected).
pub static MARKET_DATA_UP: Lazy<IntGaugeVec> = Lazy::new(|| {
    register_int_gauge_vec_with_registry!(
        "atlas_market_data_up",
        "1 if the active market-data source is connected or emitting",
        &["symbol", "source", "venue"],
        REGISTRY
    )
    .expect("register market_data_up")
});

/// Total normalized market-data events consumed by the gateway.
pub static MARKET_DATA_EVENTS_TOTAL: Lazy<IntCounterVec> = Lazy::new(|| {
    register_int_counter_vec_with_registry!(
        "atlas_market_data_events_total",
        "Total normalized market-data events consumed by the gateway",
        &["symbol", "source", "venue", "kind"],
        REGISTRY
    )
    .expect("register market_data_events_total")
});

/// Last market-data source sequence observed by the gateway.
pub static MARKET_DATA_LAST_SEQUENCE: Lazy<IntGaugeVec> = Lazy::new(|| {
    register_int_gauge_vec_with_registry!(
        "atlas_market_data_last_sequence",
        "Last market-data source sequence observed by the gateway",
        &["symbol", "source", "venue"],
        REGISTRY
    )
    .expect("register market_data_last_sequence")
});

// =============================================================================
// Process metrics (uptime)
// =============================================================================

/// Process start time (seconds since the Unix epoch).
///
/// Combined with `time()` in PromQL to compute uptime.
pub static PROCESS_START_TIME: Lazy<Gauge> = Lazy::new(|| {
    register_gauge_with_registry!(
        "atlas_process_start_time_seconds",
        "Process start time in seconds since epoch",
        REGISTRY
    )
    .expect("register process_start_time")
});

/// Records the current wall-clock time in `PROCESS_START_TIME`. Called once at startup.
pub fn record_process_start() {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    PROCESS_START_TIME.set(now);
}

/// Forces all lazy metrics to be registered so `/metrics` shows them on first scrape.
pub fn force_lazy_init() {
    let _ = &*ORDERS_PLACED_TOTAL;
    let _ = &*FILLS_TOTAL;
    let _ = &*ORDERS_REJECTED_TOTAL;
    let _ = &*ORDERS_CANCELED_TOTAL;
    let _ = &*ORDER_LATENCY_SECONDS;
    let _ = &*FILLS_PER_ORDER;
    let _ = &*KILL_SWITCH_ACTIVE;
    let _ = &*BOOK_BEST_BID;
    let _ = &*BOOK_BEST_ASK;
    let _ = &*BOOK_LEVEL_COUNT;
    let _ = &*MARKET_DATA_SOURCE_INFO;
    let _ = &*MARKET_DATA_UP;
    let _ = &*MARKET_DATA_EVENTS_TOTAL;
    let _ = &*MARKET_DATA_LAST_SEQUENCE;
    let _ = &*PROCESS_START_TIME;
}
