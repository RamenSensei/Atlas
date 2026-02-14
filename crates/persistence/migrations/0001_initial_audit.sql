-- Initial Postgres schema for the audit log.
--
-- We use a "wide-table + JSONB" hybrid: common dimensions are promoted to
-- top-level columns (cheap to index), while business payload lives in a
-- JSONB column so the schema can evolve without migration churn.

-- One row per order lifecycle event (place / cancel / fill / reject / ...).
CREATE TABLE IF NOT EXISTS atlas_order_events (
    id            BIGSERIAL PRIMARY KEY,

    -- Event metadata.
    event_seq     BIGINT      NOT NULL,                    -- application-layer sequence number
    event_type    TEXT        NOT NULL,                    -- "place" | "cancel" | "reject" | "fill" | ...
    occurred_at   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    written_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    -- Promoted business fields for indexed lookups.
    order_id_hex  TEXT        NOT NULL,                    -- OrderId rendered as hex
    client_id     TEXT,                                    -- ClientOrderId (NULL for kill switch events)
    symbol        TEXT,
    side          TEXT,                                    -- "buy" | "sell" | NULL

    -- Free-form business payload.
    payload       JSONB       NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_order_events_order_id   ON atlas_order_events (order_id_hex);
CREATE INDEX IF NOT EXISTS idx_order_events_client_id  ON atlas_order_events (client_id);
CREATE INDEX IF NOT EXISTS idx_order_events_symbol     ON atlas_order_events (symbol);
CREATE INDEX IF NOT EXISTS idx_order_events_occurred   ON atlas_order_events (occurred_at);
CREATE INDEX IF NOT EXISTS idx_order_events_seq        ON atlas_order_events (event_seq);

-- Kill-switch toggle history.
CREATE TABLE IF NOT EXISTS atlas_kill_switch_history (
    id          BIGSERIAL PRIMARY KEY,
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    is_on       BOOLEAN     NOT NULL,
    actor       TEXT        NOT NULL,
    reason      TEXT
);

-- Risk-rule configuration changes.
CREATE TABLE IF NOT EXISTS atlas_risk_rule_changes (
    id           BIGSERIAL PRIMARY KEY,
    occurred_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    rule_id      TEXT        NOT NULL,
    old_config   JSONB,
    new_config   JSONB       NOT NULL,
    actor        TEXT        NOT NULL
);
