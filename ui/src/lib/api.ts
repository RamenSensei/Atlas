import type {
  AmmLpIlRequest,
  AmmLpIlResponse,
  AmmV2SwapRequest,
  AmmV2SwapResponse,
  AmmV3SwapRequest,
  AmmV3SwapResponse,
  ApprovalDecisionRequest,
  ApprovalDecisionResponse,
  ApprovalsResponse,
  ArbitrageRequest,
  ArbitrageResponse,
  BatchAuctionRequest,
  BatchAuctionResponse,
  BookSnapshot,
  CournotEquilibriumRequest,
  CournotEquilibriumResponse,
  HealthResponse,
  InvestigateRequest,
  InvestigateResponse,
  KillSwitchResponse,
  MetricsSummary,
  PlaceOrderRequest,
  PlaceOrderResponse,
  QuantExecutionPlanRequest,
  QuantExecutionPlanResponse,
  QuantMicrostructureResponse,
  QuantResearchResponse,
  QuantUniverseResponse,
  RagSearchRequest,
  RagSearchResponse,
  RecentFillsResponse,
  RecentRejectionsResponse,
  RegretMatchingRequest,
  RegretMatchingResponse,
  ReplayLogsResponse,
  ReplayRunRequest,
  ReplayRunResponse,
  RiskRulesResponse,
  SandwichRequest,
  SandwichResponse,
  SystemInfo,
  TournamentSampleResponse,
} from './types';

/**
 * ApiError: a typed error that carries the upstream code (if any).
 * Components catch this to surface friendly messages.
 */
export class ApiError extends Error {
  readonly status: number;
  readonly code?: string;

  constructor(message: string, status: number, code?: string) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
  }
}

const DEFAULT_TIMEOUT_MS = 15_000;

interface FetchOptions {
  signal?: AbortSignal;
  timeoutMs?: number;
}

async function request<T>(
  path: string,
  init: RequestInit = {},
  options: FetchOptions = {},
): Promise<T> {
  const controller = new AbortController();
  const timeout = setTimeout(
    () => controller.abort(new DOMException('Timeout', 'TimeoutError')),
    options.timeoutMs ?? DEFAULT_TIMEOUT_MS,
  );

  // Chain caller's signal with our timeout signal.
  if (options.signal) {
    if (options.signal.aborted) controller.abort(options.signal.reason);
    else options.signal.addEventListener('abort', () => controller.abort(options.signal!.reason));
  }

  try {
    const response = await fetch(path, {
      ...init,
      signal: controller.signal,
      headers: {
        Accept: 'application/json',
        ...(init.body !== undefined ? { 'Content-Type': 'application/json' } : {}),
        ...init.headers,
      },
    });

    if (!response.ok) {
      let bodyText = '';
      let code: string | undefined;
      try {
        const body = await response.clone().json();
        if (body && typeof body === 'object') {
          bodyText = typeof body.error === 'string' ? body.error : '';
          code = typeof body.code === 'string' ? body.code : undefined;
        }
      } catch {
        try {
          bodyText = await response.text();
        } catch {
          /* fall through */
        }
      }
      const message = bodyText || `${response.status} ${response.statusText}`;
      throw new ApiError(message, response.status, code);
    }

    // Allow no-body responses.
    if (response.status === 204) return undefined as T;
    return (await response.json()) as T;
  } catch (err) {
    if (err instanceof ApiError) throw err;
    if (err instanceof DOMException && err.name === 'AbortError') {
      throw new ApiError('Request aborted', 0, 'aborted');
    }
    if (err instanceof TypeError) {
      // fetch network error (CORS, DNS, refused, etc.)
      throw new ApiError(
        'Could not reach control-plane API. Is the dev server running on :9091?',
        0,
        'network',
      );
    }
    throw new ApiError(err instanceof Error ? err.message : String(err), 0);
  } finally {
    clearTimeout(timeout);
  }
}

function get<T>(path: string, options?: FetchOptions): Promise<T> {
  return request<T>(path, { method: 'GET' }, options);
}

function post<T, B = unknown>(path: string, body: B, options?: FetchOptions): Promise<T> {
  return request<T>(path, { method: 'POST', body: JSON.stringify(body) }, options);
}

function del<T>(path: string, options?: FetchOptions): Promise<T> {
  return request<T>(path, { method: 'DELETE' }, options);
}

// -----------------------------------------------------------------------------
// API surface — mirrors docs/api-contract.md 1:1.
// -----------------------------------------------------------------------------

export const api = {
  // health
  health: (opts?: FetchOptions) => get<HealthResponse>('/healthz', opts),
  systemInfo: (opts?: FetchOptions) => get<SystemInfo>('/api/v1/system/info', opts),

  // trading
  placeOrder: (body: PlaceOrderRequest, opts?: FetchOptions) =>
    post<PlaceOrderResponse>('/api/v1/orders', body, opts),
  cancelOrder: (id: string, opts?: FetchOptions) =>
    del<{ ok: boolean; order_id: string }>(`/api/v1/orders/${encodeURIComponent(id)}`, opts),
  killSwitch: (body: { on: boolean; reason?: string; actor?: string }, opts?: FetchOptions) =>
    post<KillSwitchResponse>('/api/v1/kill-switch', body, opts),
  bookSnapshot: (symbol: string, depth = 20, opts?: FetchOptions) =>
    get<BookSnapshot>(
      `/api/v1/book/snapshot?symbol=${encodeURIComponent(symbol)}&depth=${depth}`,
      opts,
    ),
  recentFills: (limit = 50, opts?: FetchOptions) =>
    get<RecentFillsResponse>(`/api/v1/fills/recent?limit=${limit}`, opts),
  quantMicrostructure: (symbol: string, depth = 50, qty = 1, opts?: FetchOptions) =>
    get<QuantMicrostructureResponse>(
      `/api/v1/quant/microstructure?symbol=${encodeURIComponent(symbol)}&depth=${depth}&qty=${qty}`,
      opts,
    ),
  quantExecutionPlan: (body: QuantExecutionPlanRequest, opts?: FetchOptions) =>
    post<QuantExecutionPlanResponse>('/api/v1/quant/execution-plan', body, opts),
  quantResearch: (symbol: string, horizon = 240, opts?: FetchOptions) =>
    get<QuantResearchResponse>(
      `/api/v1/quant/research?symbol=${encodeURIComponent(symbol)}&horizon=${horizon}`,
      opts,
    ),
  quantUniverse: (symbols: string[], granularity = 300, opts?: FetchOptions) =>
    get<QuantUniverseResponse>(
      `/api/v1/quant/universe?symbols=${encodeURIComponent(symbols.join(','))}&granularity=${granularity}`,
      opts,
    ),

  // risk
  riskRules: (opts?: FetchOptions) => get<RiskRulesResponse>('/api/v1/risk/rules', opts),
  recentRejections: (limit = 20, opts?: FetchOptions) =>
    get<RecentRejectionsResponse>(`/api/v1/risk/recent_rejections?limit=${limit}`, opts),

  // replay
  replayLogs: (opts?: FetchOptions) => get<ReplayLogsResponse>('/api/v1/replay/logs', opts),
  replayRun: (body: ReplayRunRequest, opts?: FetchOptions) =>
    post<ReplayRunResponse>('/api/v1/replay/run', body, opts),

  // metrics
  metricsSummary: (opts?: FetchOptions) =>
    get<MetricsSummary>('/api/v1/metrics/summary', opts),

  // amm
  ammV2Swap: (body: AmmV2SwapRequest, opts?: FetchOptions) =>
    post<AmmV2SwapResponse>('/api/v1/amm/v2/swap', body, opts),
  ammV3Swap: (body: AmmV3SwapRequest, opts?: FetchOptions) =>
    post<AmmV3SwapResponse>('/api/v1/amm/v3/swap', body, opts),
  ammLpIl: (body: AmmLpIlRequest, opts?: FetchOptions) =>
    post<AmmLpIlResponse>('/api/v1/amm/lp/il', body, opts),

  // web3 / mev
  arbitrage: (body: ArbitrageRequest, opts?: FetchOptions) =>
    post<ArbitrageResponse>('/api/v1/web3/arbitrage', body, opts),
  sandwich: (body: SandwichRequest, opts?: FetchOptions) =>
    post<SandwichResponse>('/api/v1/web3/sandwich', body, opts),
  batchAuction: (body: BatchAuctionRequest, opts?: FetchOptions) =>
    post<BatchAuctionResponse>('/api/v1/web3/batch_auction', body, opts),

  // games
  regretMatching: (body: RegretMatchingRequest, opts?: FetchOptions) =>
    post<RegretMatchingResponse>('/api/v1/games/regret_matching/play', body, opts),
  tournamentSample: (opts?: FetchOptions) =>
    get<TournamentSampleResponse>('/api/v1/games/tournament/sample', opts),
  cournotEquilibrium: (body: CournotEquilibriumRequest, opts?: FetchOptions) =>
    post<CournotEquilibriumResponse>('/api/v1/games/cournot/equilibrium', body, opts),

  // copilot
  investigate: (body: InvestigateRequest, opts?: FetchOptions) =>
    post<InvestigateResponse>('/api/v1/copilot/investigate', body, opts),
  approvals: (limit = 20, opts?: FetchOptions) =>
    get<ApprovalsResponse>(`/api/v1/copilot/approvals?limit=${limit}`, opts),
  decideApproval: (id: string, body: ApprovalDecisionRequest, opts?: FetchOptions) =>
    post<ApprovalDecisionResponse>(
      `/api/v1/copilot/approvals/${encodeURIComponent(id)}`,
      body,
      opts,
    ),

  // rag
  ragSearch: (body: RagSearchRequest, opts?: FetchOptions) =>
    post<RagSearchResponse>('/api/v1/rag/search', body, opts),
};

export type Api = typeof api;
