// -----------------------------------------------------------------------------
// Types — mirror docs/api-contract.md exactly.
// Anything here that diverges from the contract is a bug in the UI.
// -----------------------------------------------------------------------------

export type Side = 'buy' | 'sell';
export type OrderType = 'limit' | 'market' | 'ioc' | 'fok' | 'post-only';
export type TimeInForce = 'gtc' | 'ioc' | 'fok' | 'day';

// ----- Health & system -------------------------------------------------------

export interface HealthResponse {
  control_plane: 'ok' | string;
  gateway: 'ok' | 'unreachable' | string;
  ai_gateway?: 'ok' | 'unreachable' | string;
}

export interface SystemService {
  name: string;
  healthy: boolean;
  address: string;
}

export interface SystemInfo {
  version: string;
  services: SystemService[];
}

// ----- Trading ---------------------------------------------------------------

export interface PlaceOrderRequest {
  symbol: string;
  side: Side;
  type: OrderType;
  tif: TimeInForce;
  price?: number;
  qty: number;
  client_order_id?: string;
}

export interface Fill {
  ts: string;
  price: number;
  qty: number;
  taker_side?: Side;
  taker_id?: string;
  maker_id?: string;
  symbol?: string;
}

export interface PlaceOrderResponse {
  order_id: string;
  status: string;
  fills: Fill[];
}

export interface KillSwitchState {
  on: boolean;
  actor?: string;
  since?: string;
}

export interface KillSwitchResponse {
  ok: boolean;
  kill_switch: KillSwitchState;
}

export type DepthLevel = [number, number];

export interface BookSnapshot {
  symbol: string;
  ts: string;
  bids: DepthLevel[];
  asks: DepthLevel[];
}

export interface RecentFillsResponse {
  fills: Fill[];
}

// ----- Quant ----------------------------------------------------------------

export type QuantUrgency = 'passive' | 'balanced' | 'urgent';

export interface QuantSweepEstimate {
  side: Side;
  qty: number;
  filled_qty: number;
  vwap: number;
  slippage_bps: number;
  complete: boolean;
}

export interface QuantMicrostructureResponse {
  symbol: string;
  ts: string;
  depth: number;
  best_bid: number;
  best_ask: number;
  mid: number;
  microprice: number;
  spread: number;
  spread_bps: number;
  bid_depth: number;
  ask_depth: number;
  imbalance: number;
  bid_notional: number;
  ask_notional: number;
  buy_sweep: QuantSweepEstimate;
  sell_sweep: QuantSweepEstimate;
  used_bid_depth: number;
  used_ask_depth: number;
}

export interface QuantExecutionPlanRequest {
  symbol: string;
  side: Side;
  qty: number;
  horizon_minutes: number;
  slices: number;
  max_participation_pct: number;
  urgency: QuantUrgency;
}

export interface QuantExecutionPlanChild {
  seq: number;
  after_seconds: number;
  qty: number;
  limit_price: number;
  style: string;
}

export interface QuantExecutionPlanResponse {
  symbol: string;
  side: Side;
  qty: number;
  horizon_minutes: number;
  slices: number;
  urgency: QuantUrgency;
  benchmark_mid: number;
  expected_vwap: number;
  expected_slippage_bps: number;
  passive_limit_price: number;
  aggressive_limit_price: number;
  participation_pct: number;
  display_depth_qty: number;
  risk_flags: string[];
  schedule: QuantExecutionPlanChild[];
}

export interface QuantResearchSource {
  id: string;
  label: string;
  kind: string;
  symbol: string;
  venue: string;
  weight: number;
  description: string;
}

export interface QuantResearchPoint {
  step: number;
  ts: string;
  label: string;
  source_id: string;
  source_label: string;
  regime: string;
  mid: number;
  return_bps: number;
  realized_vol_bps: number;
  spread_bps: number;
  imbalance: number;
  liquidity_score: number;
  toxicity_score: number;
  callback_bps: number;
  drawdown_bps: number;
  twap_bps: number;
  vwap_bps: number;
  avellaneda_stoikov_bps: number;
  rl_callback_guard_bps: number;
  twap_drawdown_bps: number;
  vwap_drawdown_bps: number;
  avellaneda_stoikov_drawdown_bps: number;
  rl_callback_guard_drawdown_bps: number;
}

export interface QuantResearchStrategy {
  source_id: string;
  source_label: string;
  name: string;
  family: string;
  last_bps: number;
  pnl_bps: number;
  max_drawdown_bps: number;
  sharpe: number;
  sortino: number;
  calmar: number;
  hit_rate: number;
  turnover: number;
  callback_capture_bps: number;
  callback_events: number;
}

export interface QuantCallbackEvent {
  source_id: string;
  source_label: string;
  regime: string;
  start_step: number;
  trough_step: number;
  recovery_step: number;
  duration_steps: number;
  depth_bps: number;
  recovery_bps: number;
  spread_at_trough_bps: number;
  toxicity_at_trough: number;
  action: string;
}

export interface QuantResearchSummary {
  max_callback_bps: number;
  worst_source_id: string;
  worst_source_label: string;
  best_strategy: string;
  best_strategy_pnl_bps: number;
  rl_guard_drawdown_bps: number;
  callback_events: number;
  data_source_count: number;
}

export interface QuantResearchResponse {
  symbol: string;
  ts: string;
  horizon_steps: number;
  market_data_source: string;
  market_data_venue: string;
  market_connected: boolean;
  sources: QuantResearchSource[];
  points: QuantResearchPoint[];
  strategies: QuantResearchStrategy[];
  callback_events: QuantCallbackEvent[];
  summary: QuantResearchSummary;
}

export interface QuantUniverseAsset {
  symbol: string;
  venue: string;
  data_source: string;
  price: number;
  return_1h_bps: number;
  return_24h_bps: number;
  realized_vol_bps: number;
  beta_to_btc: number;
  corr_to_btc: number;
  momentum_z: number;
  liquidity_score: number;
  callback_bps: number;
  max_drawdown_bps: number;
  signal_score: number;
  current_weight: number;
  target_weight: number;
  delta_weight: number;
  action: string;
  reason: string;
}

export interface QuantFactorExposure {
  factor: string;
  exposure: number;
  limit: number;
  utilization: number;
  action: string;
}

export interface QuantRiskBudget {
  gross_exposure: number;
  net_exposure: number;
  risk_mode: string;
  expected_shortfall_bps: number;
  portfolio_vol_bps: number;
  callback_at_risk_bps: number;
  max_drawdown_bps: number;
  cash_weight: number;
}

export interface QuantRebalanceTicket {
  seq: number;
  symbol: string;
  side: Side;
  target_weight: number;
  delta_weight: number;
  notional_pct: number;
  urgency: QuantUrgency;
  order_type: string;
  reason: string;
  risk_flags: string[];
}

export interface QuantUniverseResponse {
  ts: string;
  symbols: string[];
  venue: string;
  granularity: number;
  data_source: string;
  assets: QuantUniverseAsset[];
  factor_exposures: QuantFactorExposure[];
  risk_budget: QuantRiskBudget;
  rebalance_tickets: QuantRebalanceTicket[];
  correlation_matrix: number[][];
}

// ----- Risk ------------------------------------------------------------------

export interface RiskRule {
  id: string;
  name: string;
  enabled: boolean;
  severity: 'block' | 'warn' | 'info' | string;
  config: Record<string, unknown>;
}

export interface RiskRulesResponse {
  rules: RiskRule[];
}

export interface RiskRejection {
  ts: string;
  order_id: string;
  rule_id: string;
  reason: string;
}

export interface RecentRejectionsResponse {
  rejections: RiskRejection[];
}

// ----- Replay ----------------------------------------------------------------

export interface ReplayLog {
  name: string;
  size_bytes: number;
  modified: string;
  events?: number;
}

export interface ReplayLogsResponse {
  logs: ReplayLog[];
}

export interface ReplayRunRequest {
  log_name: string;
  end_seq?: number;
}

export interface ReplayRunResponse {
  checksum: string;
  events_replayed: number;
  duration_ms: number;
  final_state: Record<string, unknown>;
}

// ----- Metrics summary -------------------------------------------------------

export interface MetricPoint {
  ts: string;
  value: number;
}

export interface MetricsSummary {
  orders_total: number;
  fills_total: number;
  rejects_total: number;
  kill_switch_on: boolean;
  p99_latency_us: number;
  orders_per_min: MetricPoint[];
  source?: 'live' | 'demo' | string;
  market_data_source?: string;
  market_data_venue?: string;
  market_data_symbol?: string;
  market_data_connected?: boolean;
  market_data_events_total?: number;
}

// ----- AMM -------------------------------------------------------------------

export type AmmSide = 'x_for_y' | 'y_for_x';

export interface AmmV2SwapRequest {
  reserve_x: number;
  reserve_y: number;
  fee_bps: number;
  amount_in: number;
  side: AmmSide;
}

export interface AmmV2SwapResponse {
  amount_out: number;
  new_reserve_x: number;
  new_reserve_y: number;
  price_impact_bps: number;
  effective_price: number;
  mid_before: number;
  mid_after: number;
  k_before: number;
  k_after: number;
}

export interface AmmV3SwapRequest {
  sqrt_p_x96: string | number;
  liquidity: string | number;
  tick_current: number;
  tick_lower: number;
  tick_upper: number;
  fee_bps: number;
  amount_in: number;
  side: AmmSide;
}

export interface AmmV3SwapResponse {
  amount_out: number;
  new_sqrt_p_x96: string | number;
  new_tick: number;
  ticks_crossed: number;
  price_impact_bps: number;
  effective_price: number;
}

export interface AmmLpIlRequest {
  price_t0: number;
  price_t1: number;
}

export interface AmmLpIlResponse {
  il_pct: number;
  value_lp_quote: number;
  value_hodl_quote: number;
}

// ----- Web3 / MEV ------------------------------------------------------------

export interface PoolDef {
  reserve_x: number;
  reserve_y: number;
  fee_bps: number;
}

export interface ArbitrageRequest {
  cex_bid: number;
  cex_ask: number;
  pool: PoolDef;
}

export type ArbDirection = 'none' | 'cex_to_dex' | 'dex_to_cex';

export interface ArbitrageResponse {
  direction: ArbDirection;
  profitable: boolean;
  optimal_size: number;
  profit_quote: number;
  marginal_dex_price: number;
}

export interface SandwichRequest {
  pool: PoolDef;
  victim_dx: number;
  attacker_capital_x: number;
}

export interface SandwichTrade {
  actor: string;
  side: string;
  amount_in: number;
  amount_out: number;
  mid_after: number;
}

export interface SandwichResponse {
  attacker_profit: number;
  victim_loss: number;
  victim_received: number;
  trades: SandwichTrade[];
}

export interface BatchOrder {
  price: number;
  qty: number;
}

export interface BatchAuctionRequest {
  bids: BatchOrder[];
  asks: BatchOrder[];
}

export interface BatchAuctionResponse {
  clearing_price: number;
  matched_qty: number;
  total_surplus: number;
  fully_cow_matched_pct: number;
  residual_bids: number;
  residual_asks: number;
}

// ----- Game theory -----------------------------------------------------------

export interface RegretMatchingRequest {
  payoff_matrix: number[][];
  steps: number;
  opponent_strategy?: 'uniform' | 'best_response';
}

export interface RegretMatchingResponse {
  final_strategy: number[];
  average_strategy: number[];
  regret_history: number[];
  exploitability: number;
}

export interface RegretCurvePoint {
  step: number;
  regret: number;
}

export interface TournamentSampleResponse {
  agents: string[];
  matrix: number[][];
  meta_nash: number[];
  exploitability: number;
  regret_curve: RegretCurvePoint[];
}

export interface CournotEquilibriumRequest {
  a: number;
  b: number;
  c: number;
  n_players: number;
  max_players?: number;
}

export interface CournotPoint {
  n_players: number;
  q_per_firm: number;
  total_q: number;
  price: number;
  profit_per_firm: number;
}

export interface CournotEquilibriumResponse {
  q_per_firm: number;
  total_q: number;
  price: number;
  profit_per_firm: number;
  points: CournotPoint[];
}

// ----- Copilot ---------------------------------------------------------------

export interface TranscriptMessage {
  agent: string;
  role: string;
  content: string;
  confidence?: number;
  ts: string;
}

export interface InvestigateRequest {
  query: string;
  context_files?: string[];
}

export interface InvestigateResponse {
  transcript: TranscriptMessage[];
  overall_confidence: number;
  experiment_config?: Record<string, unknown>;
  demo_mode: boolean;
}

export interface PendingApproval {
  id: string;
  requested_at: string;
  agent: string;
  action: string;
  payload: Record<string, unknown>;
  risk_score: number;
}

export interface ApprovalsResponse {
  pending: PendingApproval[];
}

export interface ApprovalDecisionRequest {
  decision: 'approve' | 'reject';
  actor: string;
  reason?: string;
}

export interface ApprovalDecisionResponse {
  ok: boolean;
  id: string;
  decision: 'approve' | 'reject';
}

// ----- RAG -------------------------------------------------------------------

export interface RagResult {
  path: string;
  score: number;
  snippet: string;
}

export interface RagSearchRequest {
  query: string;
  k?: number;
}

export interface RagSearchResponse {
  results: RagResult[];
}

// ----- API error envelope ----------------------------------------------------

export interface ApiErrorBody {
  error: string;
  code?: string;
}
