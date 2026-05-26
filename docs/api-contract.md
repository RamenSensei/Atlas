# Atlas-MARS UI / API contract

The UI talks to **one** origin: the Go control-plane at `http://localhost:9091`.
Everything is JSON. CORS allows the Vite dev origin (`http://localhost:5173`).

## Conventions

- Numeric prices and quantities use **scale-8 fixed point** when crossing the
  Rust boundary; the AI surfaces use plain floats.
- All timestamps are RFC3339 strings unless noted as Unix nanos.
- Side: `"buy"` or `"sell"`.
- Errors return `{ "error": "<message>", "code": "<short>" }` with HTTP 4xx/5xx.

## Health & system

```
GET  /healthz
  -> { control_plane: "ok", gateway: "ok"|"unreachable", ai_gateway: "ok"|... }

GET  /api/v1/system/info
  -> { version, services: [{name, healthy, address}] }
```

## Trading (already in control-plane today; documented here for completeness)

```
POST /api/v1/orders
  { symbol, side, type, tif, price?, qty, client_order_id? }
  -> { order_id, status, fills[] }

DELETE /api/v1/orders/{id}
  -> { ok, order_id }

POST /api/v1/kill-switch
  { on, reason?, actor? }
  -> { ok, kill_switch: { on, actor, since } }

GET  /api/v1/book/snapshot?symbol=BTC-USD&depth=20
  -> { symbol, ts, bids: [[price, qty], ...], asks: [[price, qty], ...] }

GET  /api/v1/fills/recent?limit=50
  -> { fills: [{ ts, symbol, price, qty, taker_side, taker_id, maker_id }] }
```

## Risk

```
GET  /api/v1/risk/rules
  -> { rules: [{ id, name, enabled, severity, config }] }

GET  /api/v1/risk/recent_rejections?limit=20
  -> { rejections: [{ ts, order_id, rule_id, reason }] }
```

## Replay / backtest

```
GET  /api/v1/replay/logs
  -> { logs: [{ name, size_bytes, modified, events?: integer }] }

POST /api/v1/replay/run
  { log_name, end_seq?: integer }
  -> { checksum, events_replayed, duration_ms, final_state: {...} }
```

## Metrics summary

```
GET  /api/v1/metrics/summary
  -> {
       orders_total, fills_total, rejects_total,
       kill_switch_on: bool,
       p99_latency_us,
       orders_per_min: [{ ts, value }, ...],
       source: "live"|"demo",
       market_data_source,
       market_data_venue,
       market_data_symbol,
       market_data_connected: bool,
       market_data_events_total
     }
```

## Quant analytics

```
GET /api/v1/quant/microstructure?symbol=BTC-USD&depth=50&qty=1
  -> { best_bid, best_ask, mid, microprice, spread_bps,
       bid_depth, ask_depth, imbalance, buy_sweep, sell_sweep,
       used_bid_depth, used_ask_depth }

POST /api/v1/quant/execution-plan
  { symbol, side, qty, horizon_minutes, slices,
    max_participation_pct, urgency: "passive"|"balanced"|"urgent" }
  -> { benchmark_mid, expected_vwap, expected_slippage_bps,
       participation_pct, risk_flags, schedule: [{ after_seconds, qty, limit_price, style }] }

GET /api/v1/quant/research?symbol=BTC-USD&horizon=240
  -> { market_data_source, sources: [{ id, kind, symbol, venue, weight }],
       points: [{ source_id, step, mid, return_bps, callback_bps, drawdown_bps,
                  twap_bps, vwap_bps, avellaneda_stoikov_bps,
                  rl_callback_guard_bps, liquidity_score, toxicity_score }],
       strategies: [{ source_id, name, pnl_bps, max_drawdown_bps, sharpe,
                      sortino, hit_rate, callback_capture_bps }],
       callback_events: [{ source_id, start_step, trough_step, depth_bps,
                           duration_steps, toxicity_at_trough, action }],
       summary: { max_callback_bps, best_strategy, callback_events,
                  data_source_count } }

GET /api/v1/quant/universe?symbols=BTC-USD,ETH-USD,SOL-USD,XRP-USD,DOGE-USD&granularity=300
  -> { data_source: "coinbase_exchange_rest"|"derived_fallback",
       assets: [{ symbol, price, return_1h_bps, return_24h_bps,
                  realized_vol_bps, beta_to_btc, corr_to_btc,
                  callback_bps, max_drawdown_bps, signal_score,
                  current_weight, target_weight, delta_weight, action }],
       factor_exposures: [{ factor, exposure, limit, utilization, action }],
       risk_budget: { risk_mode, gross_exposure, expected_shortfall_bps,
                      portfolio_vol_bps, callback_at_risk_bps, cash_weight },
       rebalance_tickets: [{ symbol, side, notional_pct, urgency,
                             order_type, reason, risk_flags }],
       correlation_matrix: [[number]] }
```

## AMM (proxied to ai-gateway)

```
POST /api/v1/amm/v2/swap
  { reserve_x, reserve_y, fee_bps, amount_in, side: "x_for_y"|"y_for_x" }
  -> { amount_out, new_reserve_x, new_reserve_y, price_impact_bps,
       effective_price, mid_before, mid_after, k_before, k_after }

POST /api/v1/amm/v3/swap
  { sqrt_p_x96, liquidity, tick_current, tick_lower, tick_upper,
    fee_bps, amount_in, side }
  -> { amount_out, new_sqrt_p_x96, new_tick, ticks_crossed,
       price_impact_bps, effective_price }

POST /api/v1/amm/lp/il
  { price_t0, price_t1 }
  -> { il_pct, value_lp_quote, value_hodl_quote }
```

## Web3 / MEV

```
POST /api/v1/web3/arbitrage
  { cex_bid, cex_ask, pool: { reserve_x, reserve_y, fee_bps } }
  -> { direction: "none"|"cex_to_dex"|"dex_to_cex",
       profitable: bool, optimal_size, profit_quote, marginal_dex_price }

POST /api/v1/web3/sandwich
  { pool: { reserve_x, reserve_y, fee_bps }, victim_dx, attacker_capital_x }
  -> { attacker_profit, victim_loss, victim_received,
       trades: [{ actor, side, amount_in, amount_out, mid_after }] }

POST /api/v1/web3/batch_auction
  { bids: [{ price, qty }], asks: [{ price, qty }] }
  -> { clearing_price, matched_qty, total_surplus, fully_cow_matched_pct,
       residual_bids, residual_asks }
```

## Game theory

```
POST /api/v1/games/regret_matching/play
  { payoff_matrix: [[number]], steps, opponent_strategy?: "uniform"|"best_response" }
  -> { final_strategy, average_strategy, regret_history, exploitability }

GET  /api/v1/games/tournament/sample
  -> { agents: string[], matrix: [[number]], meta_nash: number[],
       exploitability: number, regret_curve: [{step, regret}] }
```

## Copilot (LLM committee)

The Anthropic API is hit when `ANTHROPIC_API_KEY` is set on the ai-gateway;
otherwise a canned demo transcript is returned so the UI works offline.

```
POST /api/v1/copilot/investigate
  { query, context_files?: string[] }
  -> { transcript: [{ agent, role, content, confidence?, ts }],
       overall_confidence, experiment_config?: object, demo_mode: bool }

GET  /api/v1/copilot/approvals?limit=20
  -> { pending: [{ id, requested_at, agent, action, payload, risk_score }] }

POST /api/v1/copilot/approvals/{id}
  { decision: "approve"|"reject", actor, reason? }
  -> { ok, id, decision }
```

## RAG

```
POST /api/v1/rag/search
  { query, k?: integer }
  -> { results: [{ path, score, snippet }] }
```

## WebSocket (optional, used on the Trading page)

```
GET  /ws/book?symbol=BTC-USD
  -> stream of { ts, bids, asks } frames as the book changes
```

## Static UI

In production the control-plane serves `ui/dist/` at `/`. Anything that does
not match an API route falls through to the SPA's `index.html` so client-side
routing works on refresh.
