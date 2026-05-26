import * as React from 'react';
import { useQuery } from '@tanstack/react-query';
import {
  Bar,
  BarChart,
  CartesianGrid,
  ReferenceLine,
  Tooltip as RTooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { RefreshCw, SlidersHorizontal } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { ChartFrame } from '@/components/domain/ChartFrame';
import { DataTable, type Column } from '@/components/domain/DataTable';
import { Empty } from '@/components/ui/empty';
import { Skeleton } from '@/components/ui/skeleton';
import { api } from '@/lib/api';
import { formatBps, formatNumber, formatPct, formatPrice } from '@/lib/format';
import { cn } from '@/lib/cn';
import type {
  QuantFactorExposure,
  QuantRebalanceTicket,
  QuantUniverseAsset,
} from '@/lib/types';

const UNIVERSES = {
  core: ['BTC-USD', 'ETH-USD', 'SOL-USD', 'XRP-USD', 'DOGE-USD'],
  liquidity: ['BTC-USD', 'ETH-USD', 'SOL-USD', 'LINK-USD'],
  callback: ['BTC-USD', 'ETH-USD', 'SOL-USD', 'DOGE-USD', 'LINK-USD'],
} as const;

type UniverseKey = keyof typeof UNIVERSES;

export function QuantOpsPanel(): React.ReactElement {
  const [universe, setUniverse] = React.useState<UniverseKey>('core');
  const symbols = React.useMemo(() => [...UNIVERSES[universe]], [universe]);
  const query = useQuery({
    queryKey: ['quant-universe', universe],
    queryFn: ({ signal }) => api.quantUniverse(symbols, 300, { signal }),
    refetchInterval: 15_000,
  });

  const risk = query.data?.risk_budget;
  const assets = query.data?.assets ?? [];
  const tickets = query.data?.rebalance_tickets ?? [];

  return (
    <Card data-testid="quant-ops-card">
      <CardHeader className="flex-row items-center justify-between gap-3">
        <div>
          <CardTitle>Quant ops console</CardTitle>
          <div className="mt-1 flex flex-wrap gap-2">
            <Badge variant={query.data?.data_source === 'coinbase_exchange_rest' ? 'success' : 'outline'}>
              {query.data?.data_source ?? 'loading'}
            </Badge>
            <Badge variant="outline" monospace>
              {symbols.length} coins
            </Badge>
            <Badge variant={risk?.risk_mode === 'normal' ? 'success' : 'danger'} monospace>
              {risk?.risk_mode ?? 'risk'}
            </Badge>
          </div>
        </div>
        <div className="flex flex-wrap justify-end gap-2">
          {(Object.keys(UNIVERSES) as UniverseKey[]).map((key) => (
            <Button
              key={key}
              type="button"
              size="sm"
              variant={universe === key ? 'default' : 'outline'}
              data-testid={`quant-universe-${key}`}
              aria-pressed={universe === key}
              onClick={() => setUniverse(key)}
            >
              <SlidersHorizontal className="h-3.5 w-3.5" />
              {key}
            </Button>
          ))}
          <Button
            type="button"
            variant="outline"
            size="icon"
            onClick={() => query.refetch()}
            data-testid="quant-ops-refresh"
            aria-label="Refresh quant universe"
          >
            <RefreshCw className="h-4 w-4" />
          </Button>
        </div>
      </CardHeader>
      <CardContent>
        {query.isLoading ? (
          <Skeleton className="h-[560px]" />
        ) : !query.data ? (
          <Empty title="No universe data" description="The quant universe endpoint did not return assets." size="sm" />
        ) : (
          <div className="space-y-4">
            <div className="grid grid-cols-2 gap-3 lg:grid-cols-5" data-testid="quant-ops-risk">
              <RiskCell label="Gross" value={formatPct((risk?.gross_exposure ?? 0) * 100, { signed: false, digits: 1 })} />
              <RiskCell label="Expected shortfall" value={formatBps(risk?.expected_shortfall_bps, 1)} />
              <RiskCell label="Callback at risk" value={formatBps(risk?.callback_at_risk_bps, 1)} />
              <RiskCell label="Portfolio vol" value={formatBps(risk?.portfolio_vol_bps, 1)} />
              <RiskCell label="Cash" value={formatPct((risk?.cash_weight ?? 0) * 100, { signed: false, digits: 1 })} />
            </div>

            <div className="grid grid-cols-1 gap-4 xl:grid-cols-[1fr_0.75fr]">
              <div data-testid="quant-ops-assets">
                <AssetTable rows={assets} />
              </div>
              <div className="rounded-md border border-neutral-200 p-3 dark:border-neutral-800">
                <div className="mb-2 flex items-center justify-between gap-3">
                  <p className="text-[12px] font-semibold text-neutral-900 dark:text-neutral-100">
                    Factor exposure
                  </p>
                  <Badge variant="outline" monospace>
                    {query.data.venue}
                  </Badge>
                </div>
                <FactorChart rows={query.data.factor_exposures} />
              </div>
            </div>

            <div data-testid="quant-ops-tickets">
              <TicketTable rows={tickets} />
            </div>
          </div>
        )}
      </CardContent>
    </Card>
  );
}

function AssetTable({ rows }: { rows: QuantUniverseAsset[] }): React.ReactElement {
  const columns: Column<QuantUniverseAsset>[] = [
    {
      key: 'symbol',
      header: 'Coin',
      cell: (row) => (
        <div>
          <div className="font-mono text-[12px]">{row.symbol}</div>
          <div className="text-[10px] text-neutral-500 dark:text-neutral-400">{row.action}</div>
        </div>
      ),
    },
    {
      key: 'price',
      header: 'Price',
      align: 'right',
      cell: (row) => <span className="font-mono">{formatPrice(row.price, { symbol: row.symbol })}</span>,
    },
    {
      key: 'ret',
      header: '1h / 24h',
      align: 'right',
      cell: (row) => (
        <span className={cn('font-mono', row.return_1h_bps >= 0 ? 'text-green-600 dark:text-green-400' : 'text-red-600 dark:text-red-400')}>
          {formatBps(row.return_1h_bps, 1)} / {formatBps(row.return_24h_bps, 1)}
        </span>
      ),
    },
    {
      key: 'risk',
      header: 'Vol / Callback',
      align: 'right',
      cell: (row) => (
        <span className="font-mono">
          {formatBps(row.realized_vol_bps, 1)} / {formatBps(row.callback_bps, 1)}
        </span>
      ),
    },
    {
      key: 'factor',
      header: 'Beta / Corr',
      align: 'right',
      cell: (row) => (
        <span className="font-mono">
          {row.beta_to_btc.toFixed(2)} / {row.corr_to_btc.toFixed(2)}
        </span>
      ),
    },
    {
      key: 'score',
      header: 'Signal',
      align: 'right',
      cell: (row) => <span className="font-mono">{formatNumber(row.signal_score, { maximumFractionDigits: 2 })}</span>,
    },
    {
      key: 'weight',
      header: 'Target / Δ',
      align: 'right',
      cell: (row) => (
        <span className="font-mono">
          {formatPct(row.target_weight * 100, { signed: false, digits: 1 })} / {formatPct(row.delta_weight * 100, { digits: 1 })}
        </span>
      ),
    },
  ];
  return <DataTable rows={rows} columns={columns} rowKey={(row) => row.symbol} emptyTitle="No assets" />;
}

function FactorChart({ rows }: { rows: QuantFactorExposure[] }): React.ReactElement {
  if (rows.length === 0) {
    return <Empty title="No factor exposures" size="sm" />;
  }
  return (
    <ChartFrame height={268} className="text-neutral-600 dark:text-neutral-300">
      {({ width, height }) => (
        <BarChart width={width} height={height} data={rows} layout="vertical" margin={{ top: 8, right: 12, bottom: 8, left: 12 }}>
          <CartesianGrid strokeDasharray="2 2" />
          <XAxis type="number" tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.55 }} />
          <YAxis dataKey="factor" type="category" tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.65 }} width={92} />
          <ReferenceLine x={1} stroke="currentColor" strokeOpacity={0.35} />
          <RTooltip formatter={(value: unknown, name: unknown) => [formatNumber(Number(value ?? 0), { maximumFractionDigits: 2 }), String(name)]} />
          <Bar dataKey="utilization" name="Utilization" fill="#0ea5e9" radius={[0, 4, 4, 0]} isAnimationActive={false} />
        </BarChart>
      )}
    </ChartFrame>
  );
}

function TicketTable({ rows }: { rows: QuantRebalanceTicket[] }): React.ReactElement {
  const columns: Column<QuantRebalanceTicket>[] = [
    { key: 'seq', header: '#', cell: (row) => <span className="font-mono">{row.seq}</span> },
    { key: 'symbol', header: 'Coin', cell: (row) => <span className="font-mono">{row.symbol}</span> },
    {
      key: 'side',
      header: 'Side',
      cell: (row) => <Badge variant={row.side === 'buy' ? 'success' : 'danger'}>{row.side}</Badge>,
    },
    { key: 'notional', header: 'Notional', align: 'right', cell: (row) => <span className="font-mono">{row.notional_pct.toFixed(2)}%</span> },
    { key: 'urgency', header: 'Urgency', align: 'right', cell: (row) => <Badge variant="outline">{row.urgency}</Badge> },
    { key: 'order', header: 'Order', align: 'right', cell: (row) => <span className="font-mono">{row.order_type}</span> },
    { key: 'reason', header: 'Reason', cell: (row) => <span className="text-[12px]">{row.reason}</span> },
  ];
  return <DataTable rows={rows} columns={columns} rowKey={(row) => String(row.seq)} emptyTitle="No rebalance tickets" />;
}

function RiskCell({ label, value }: { label: string; value: React.ReactNode }): React.ReactElement {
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
