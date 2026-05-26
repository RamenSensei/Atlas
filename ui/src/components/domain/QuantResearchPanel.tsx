import * as React from 'react';
import { useQuery } from '@tanstack/react-query';
import {
  Area,
  AreaChart,
  CartesianGrid,
  Line,
  LineChart,
  Tooltip as RTooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { RefreshCw } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { ChartFrame } from '@/components/domain/ChartFrame';
import { DataTable, type Column } from '@/components/domain/DataTable';
import { Empty } from '@/components/ui/empty';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { Skeleton } from '@/components/ui/skeleton';
import { api } from '@/lib/api';
import { formatBps, formatNumber, formatPct } from '@/lib/format';
import type {
  QuantCallbackEvent,
  QuantResearchPoint,
  QuantResearchStrategy,
} from '@/lib/types';

interface QuantResearchPanelProps {
  symbol: string;
}

const RESEARCH_SYMBOLS = ['BTC-USD', 'ETH-USD', 'SOL-USD', 'XRP-USD', 'DOGE-USD', 'LINK-USD'] as const;

export function QuantResearchPanel({ symbol }: QuantResearchPanelProps): React.ReactElement {
  const [researchSymbol, setResearchSymbol] = React.useState(symbol);
  const [sourceId, setSourceId] = React.useState<string>('');
  const [horizon, setHorizon] = React.useState(240);
  const research = useQuery({
    queryKey: ['quant-research', researchSymbol, horizon],
    queryFn: ({ signal }) => api.quantResearch(researchSymbol, horizon, { signal }),
    refetchInterval: 10_000,
  });

  React.useEffect(() => {
    if (!research.data?.sources.length) return;
    if (!sourceId || !research.data.sources.some((source) => source.id === sourceId)) {
      setSourceId(research.data.sources[0].id);
    }
  }, [research.data, sourceId]);

  const selectedSource = research.data?.sources.find((source) => source.id === sourceId);
  const points = React.useMemo(
    () => (research.data?.points ?? []).filter((point) => point.source_id === sourceId),
    [research.data?.points, sourceId],
  );
  const strategies = React.useMemo(
    () => (research.data?.strategies ?? []).filter((row) => row.source_id === sourceId),
    [research.data?.strategies, sourceId],
  );
  const events = React.useMemo(
    () => (research.data?.callback_events ?? []).filter((event) => event.source_id === sourceId),
    [research.data?.callback_events, sourceId],
  );

  return (
    <Card data-testid="quant-research-card">
      <CardHeader className="flex-row items-center justify-between gap-3">
        <div>
          <CardTitle>Quant research curves</CardTitle>
          <div className="mt-1 flex flex-wrap gap-2">
            <Badge variant={research.data?.market_connected ? 'success' : 'outline'}>
              {research.data?.market_data_source ?? 'loading'}
            </Badge>
            <Badge variant="outline" monospace>
              {research.data?.summary.data_source_count ?? 0} sources
            </Badge>
            <Badge variant="outline" monospace>
              callbacks {research.data?.summary.callback_events ?? 0}
            </Badge>
          </div>
        </div>
        <div className="flex flex-wrap items-center justify-end gap-2">
          <Select value={researchSymbol} onValueChange={setResearchSymbol}>
            <SelectTrigger className="w-[128px]" data-testid="quant-research-symbol">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {RESEARCH_SYMBOLS.map((value) => (
                <SelectItem key={value} value={value} data-testid={`quant-research-symbol-${value}`}>
                  {value}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          <Select value={String(horizon)} onValueChange={(value) => setHorizon(Number(value))}>
            <SelectTrigger className="w-[112px]" data-testid="quant-research-horizon">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {[120, 240, 360, 720].map((value) => (
                <SelectItem key={value} value={String(value)} data-testid={`quant-research-horizon-${value}`}>
                  {value}m
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          <Select value={sourceId} onValueChange={setSourceId}>
            <SelectTrigger className="w-[206px]" data-testid="quant-research-source">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {(research.data?.sources ?? []).map((source) => (
                <SelectItem key={source.id} value={source.id} data-testid={`quant-research-source-${source.id}`}>
                  {source.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          <Button
            type="button"
            variant="outline"
            size="icon"
            onClick={() => research.refetch()}
            data-testid="quant-research-refresh"
            aria-label="Refresh quant research"
          >
            <RefreshCw className="h-4 w-4" />
          </Button>
        </div>
      </CardHeader>
      <CardContent>
        {research.isLoading ? (
          <Skeleton className="h-[520px]" />
        ) : !research.data || !selectedSource ? (
          <Empty title="No research data" description="The quant research endpoint did not return scenarios." size="sm" />
        ) : (
          <div className="space-y-4">
            <div className="grid grid-cols-2 gap-3 lg:grid-cols-4" data-testid="quant-research-summary">
              <ResearchMetric label="Worst callback" value={formatBps(research.data.summary.max_callback_bps, 2)} />
              <ResearchMetric label="Worst source" value={research.data.summary.worst_source_label || selectedSource.label} />
              <ResearchMetric label="Best strategy" value={research.data.summary.best_strategy || '—'} />
              <ResearchMetric label="RL guard DD" value={formatBps(research.data.summary.rl_guard_drawdown_bps, 2)} />
            </div>

            <div className="grid grid-cols-1 gap-4 xl:grid-cols-[1.2fr_0.8fr]">
              <div className="rounded-md border border-neutral-200 p-3 dark:border-neutral-800">
                <div className="mb-2 flex items-center justify-between gap-3">
                  <div>
                    <p className="text-[12px] font-semibold text-neutral-900 dark:text-neutral-100">
                      {selectedSource.label}
                    </p>
                    <p className="text-[11px] text-neutral-500 dark:text-neutral-400">
                      {selectedSource.kind} / {selectedSource.venue} / {selectedSource.symbol}
                    </p>
                  </div>
                  <Badge variant="outline" monospace>
                    w {selectedSource.weight.toFixed(2)}
                  </Badge>
                </div>
                <StrategyCurve points={points} />
              </div>

              <div className="rounded-md border border-neutral-200 p-3 dark:border-neutral-800">
                <div className="mb-2 flex items-center justify-between gap-3">
                  <p className="text-[12px] font-semibold text-neutral-900 dark:text-neutral-100">
                    Callback / drawdown
                  </p>
                  <Badge variant={events.length > 0 ? 'danger' : 'success'} monospace>
                    {events.length} events
                  </Badge>
                </div>
                <CallbackCurve points={points} />
              </div>
            </div>

            <div className="grid grid-cols-1 gap-4 xl:grid-cols-[1fr_1fr]">
              <StrategyTable rows={strategies} />
              <CallbackEventTable rows={events} />
            </div>
          </div>
        )}
      </CardContent>
    </Card>
  );
}

function StrategyCurve({ points }: { points: QuantResearchPoint[] }): React.ReactElement {
  if (points.length < 2) {
    return <Empty title="No curve" description="Waiting for research samples." size="sm" />;
  }
  return (
    <div data-testid="quant-research-equity-chart">
      <ChartFrame height={286} className="text-neutral-600 dark:text-neutral-300">
        {({ width, height }) => (
          <LineChart width={width} height={height} data={points} margin={{ top: 8, right: 12, bottom: 8, left: 0 }}>
            <CartesianGrid strokeDasharray="2 2" />
            <XAxis dataKey="label" minTickGap={26} tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.55 }} />
            <YAxis tickFormatter={(value) => `${Number(value).toFixed(0)}`} tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.55 }} width={48} />
            <RTooltip formatter={(value: unknown, name: unknown) => [formatBps(Number(value ?? 0), 2), String(name)]} />
            <Line dataKey="twap_bps" name="TWAP" stroke="#64748b" strokeWidth={1.2} dot={false} isAnimationActive={false} />
            <Line dataKey="vwap_bps" name="VWAP" stroke="#0ea5e9" strokeWidth={1.4} dot={false} isAnimationActive={false} />
            <Line dataKey="avellaneda_stoikov_bps" name="Avellaneda-Stoikov" stroke="#f59e0b" strokeWidth={1.2} dot={false} isAnimationActive={false} />
            <Line dataKey="rl_callback_guard_bps" name="RL callback guard" stroke="#22c55e" strokeWidth={1.8} dot={false} isAnimationActive={false} />
          </LineChart>
        )}
      </ChartFrame>
    </div>
  );
}

function CallbackCurve({ points }: { points: QuantResearchPoint[] }): React.ReactElement {
  if (points.length < 2) {
    return <Empty title="No callback curve" description="Waiting for research samples." size="sm" />;
  }
  return (
    <div data-testid="quant-research-callback-chart">
      <ChartFrame height={286} className="text-neutral-600 dark:text-neutral-300">
        {({ width, height }) => (
          <AreaChart width={width} height={height} data={points} margin={{ top: 8, right: 12, bottom: 8, left: 0 }}>
            <defs>
              <linearGradient id="callbackDepth" x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor="#ef4444" stopOpacity={0.35} />
                <stop offset="100%" stopColor="#ef4444" stopOpacity={0.03} />
              </linearGradient>
            </defs>
            <CartesianGrid strokeDasharray="2 2" />
            <XAxis dataKey="label" minTickGap={26} tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.55 }} />
            <YAxis tickFormatter={(value) => `${Number(value).toFixed(0)}`} tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.55 }} width={48} />
            <RTooltip
              formatter={(value: unknown, name: unknown) => {
                const key = String(name);
                const numeric = Number(value ?? 0);
                if (key.includes('score')) return [formatNumber(numeric, { maximumFractionDigits: 2 }), key];
                return [formatBps(numeric, 2), key];
              }}
            />
            <Area dataKey="callback_bps" name="Callback depth" stroke="#ef4444" strokeWidth={1.5} fill="url(#callbackDepth)" isAnimationActive={false} />
            <Line dataKey="realized_vol_bps" name="Realized vol" stroke="#0ea5e9" strokeWidth={1.3} dot={false} isAnimationActive={false} />
            <Line dataKey="spread_bps" name="Spread" stroke="#f59e0b" strokeWidth={1.2} dot={false} isAnimationActive={false} />
          </AreaChart>
        )}
      </ChartFrame>
    </div>
  );
}

function StrategyTable({ rows }: { rows: QuantResearchStrategy[] }): React.ReactElement {
  const columns: Column<QuantResearchStrategy>[] = [
    { key: 'name', header: 'Strategy', cell: (row) => <span>{row.name}</span> },
    { key: 'pnl', header: 'PnL', align: 'right', cell: (row) => <span className="font-mono">{formatBps(row.pnl_bps, 2)}</span> },
    { key: 'dd', header: 'Max DD', align: 'right', cell: (row) => <span className="font-mono">{formatBps(row.max_drawdown_bps, 2)}</span> },
    { key: 'sharpe', header: 'Sharpe', align: 'right', cell: (row) => <span className="font-mono">{formatNumber(row.sharpe, { maximumFractionDigits: 2 })}</span> },
    { key: 'hit', header: 'Hit', align: 'right', cell: (row) => <span className="font-mono">{formatPct(row.hit_rate * 100, { signed: false, digits: 1 })}</span> },
    { key: 'capture', header: 'Capture', align: 'right', cell: (row) => <span className="font-mono">{formatBps(row.callback_capture_bps, 2)}</span> },
  ];
  return (
    <div data-testid="quant-research-strategies">
      <DataTable rows={rows} columns={columns} rowKey={(row) => row.name} emptyTitle="No strategy metrics" />
    </div>
  );
}

function CallbackEventTable({ rows }: { rows: QuantCallbackEvent[] }): React.ReactElement {
  const columns: Column<QuantCallbackEvent>[] = [
    { key: 'trough', header: 'Trough', cell: (row) => <span className="font-mono">t{row.trough_step}</span> },
    { key: 'depth', header: 'Depth', align: 'right', cell: (row) => <span className="font-mono">{formatBps(row.depth_bps, 2)}</span> },
    { key: 'duration', header: 'Duration', align: 'right', cell: (row) => <span className="font-mono">{row.duration_steps}m</span> },
    { key: 'tox', header: 'Toxicity', align: 'right', cell: (row) => <span className="font-mono">{row.toxicity_at_trough.toFixed(2)}</span> },
    { key: 'action', header: 'Action', cell: (row) => <span className="text-[12px]">{row.action}</span> },
  ];
  return (
    <div data-testid="quant-research-callback-events">
      <DataTable rows={rows.slice(0, 6)} columns={columns} rowKey={(row) => `${row.source_id}-${row.start_step}-${row.trough_step}`} emptyTitle="No callback events" />
    </div>
  );
}

function ResearchMetric({ label, value }: { label: string; value: React.ReactNode }): React.ReactElement {
  return (
    <div className="rounded-md border border-neutral-200 px-3 py-2 dark:border-neutral-800">
      <div className="text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
        {label}
      </div>
      <div className="mt-1 truncate font-mono text-[13px] text-neutral-900 dark:text-neutral-100">
        {value}
      </div>
    </div>
  );
}
