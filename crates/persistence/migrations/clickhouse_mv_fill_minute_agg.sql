CREATE MATERIALIZED VIEW IF NOT EXISTS mv_fill_minute_agg
TO fill_minute_agg AS
SELECT
    symbol,
    toStartOfMinute(ts) AS minute,
    sum(toInt128(qty_raw))                            AS volume_raw,
    sum(toInt128(price_raw) * toInt128(qty_raw))      AS notional_raw,
    count() AS trades_count
FROM fill_events
GROUP BY symbol, minute
