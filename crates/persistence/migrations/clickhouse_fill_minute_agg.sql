CREATE TABLE IF NOT EXISTS fill_minute_agg (
    symbol         LowCardinality(String),
    minute         DateTime,
    volume_raw     Int128,
    notional_raw   Int128,
    trades_count   UInt32
)
ENGINE = SummingMergeTree
PARTITION BY toYYYYMM(minute)
ORDER BY (symbol, minute)
