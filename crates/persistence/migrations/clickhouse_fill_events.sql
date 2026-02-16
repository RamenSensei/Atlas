CREATE TABLE IF NOT EXISTS fill_events (
    trade_id        UInt64,
    symbol          LowCardinality(String),
    maker_order_id  UInt64,
    taker_order_id  UInt64,
    taker_side      Enum8('buy' = 1, 'sell' = 2),
    price_raw       Int64,
    qty_raw         Int64,
    ts              DateTime64(9, 'UTC'),
    inserted_at     DateTime DEFAULT now()
)
ENGINE = ReplacingMergeTree(inserted_at)
PARTITION BY toYYYYMM(ts)
ORDER BY (symbol, ts, trade_id)
TTL ts + INTERVAL 90 DAY
