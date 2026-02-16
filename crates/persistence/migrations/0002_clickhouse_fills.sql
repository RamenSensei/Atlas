-- ClickHouse schema for the time-series fills store.
--
-- ClickHouse SQL is distinct enough from Postgres that we apply this file
-- via the persistence crate's own ClickHouse HTTP client rather than the
-- sqlx migrator used for Postgres.
--
-- Design choices:
--   * fill_events is columnar with primary key (symbol, ts).
--   * ReplacingMergeTree de-duplicates rows that share trade_id.
--   * TTL keeps 90 days of raw rows. Tighten or extend depending on
--     regulatory retention requirements.

CREATE TABLE IF NOT EXISTS fill_events (
    trade_id        UInt64,
    symbol          LowCardinality(String),
    maker_order_id  UInt64,
    taker_order_id  UInt64,
    taker_side      Enum8('buy' = 1, 'sell' = 2),
    price_raw       Int64,                   -- scale=8 fixed-point
    qty_raw         Int64,                   -- scale=8 fixed-point
    ts              DateTime64(9, 'UTC'),    -- nanosecond resolution
    inserted_at     DateTime DEFAULT now()
)
ENGINE = ReplacingMergeTree(inserted_at)
PARTITION BY toYYYYMM(ts)
ORDER BY (symbol, ts, trade_id)
TTL ts + INTERVAL 90 DAY;

-- Per-minute VWAP / volume / trade-count aggregation backing dashboards.
CREATE TABLE IF NOT EXISTS fill_minute_agg (
    symbol         LowCardinality(String),
    minute         DateTime,
    volume_raw     Int128,
    notional_raw   Int128,
    trades_count   UInt32
)
ENGINE = SummingMergeTree
PARTITION BY toYYYYMM(minute)
ORDER BY (symbol, minute);

CREATE MATERIALIZED VIEW IF NOT EXISTS mv_fill_minute_agg
TO fill_minute_agg AS
SELECT
    symbol,
    toStartOfMinute(ts) AS minute,
    sum(toInt128(qty_raw))                            AS volume_raw,
    sum(toInt128(price_raw) * toInt128(qty_raw))      AS notional_raw,
    count() AS trades_count
FROM fill_events
GROUP BY symbol, minute;
