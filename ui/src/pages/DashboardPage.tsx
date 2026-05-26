import * as React from 'react';
import { useQuery } from '@tanstack/react-query';
import { ArrowDownRight, ArrowUpRight, CircleAlert, Clock, Database, Receipt } from 'lucide-react';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Badge } from '@/components/ui/badge';
import { MetricCard } from '@/components/domain/MetricCard';
import {
  DepthCurveChart,
  MicrostructureChart,
  QuantMetricStrip,
  computeBookQuantMetrics,
  useRollingMarketSeries,
} from '@/components/domain/QuantCharts';
import { Empty } from '@/components/ui/empty';
import { Skeleton } from '@/components/ui/skeleton';
import { PageHeader } from '@/components/domain/PageHeader';
import { api } from '@/lib/api';
import {
  formatBps,
  formatCompact,
  formatClock,
  formatMicros,
  formatPrice,
  formatRelativeTime,
} from '@/lib/format';
import { useDocumentTitle } from '@/lib/hooks/useDocumentTitle';
import { cn } from '@/lib/cn';
import type { Fill } from '@/lib/types';

export function DashboardPage(): React.ReactElement {
  useDocumentTitle('Dashboard');

  const metrics = useQuery({
    queryKey: ['metrics-summary'],
    queryFn: ({ signal }) => api.metricsSummary({ signal }),
    refetchInterval: 5000,
  });

  const fills = useQuery({
    queryKey: ['recent-fills', 20],
    queryFn: ({ signal }) => api.recentFills(20, { signal }),
    refetchInterval: 4000,
  });

  const book = useQuery({
    queryKey: ['dashboard-book-snapshot', 'BTC-USD', 50],
    queryFn: ({ signal }) => api.bookSnapshot('BTC-USD', 50, { signal }),
    refetchInterval: 1500,
    refetchOnMount: 'always',
  });

  const system = useQuery({
    queryKey: ['system-info'],
    queryFn: ({ signal }) => api.systemInfo({ signal }),
    refetchInterval: 15_000,
  });

  const rejections = useQuery({
    queryKey: ['recent-rejections', 5],
    queryFn: ({ signal }) => api.recentRejections(5, { signal }),
    refetchInterval: 15_000,
  });

  const rules = useQuery({
    queryKey: ['risk-rules'],
    queryFn: ({ signal }) => api.riskRules({ signal }),
  });

  const quant = React.useMemo(() => computeBookQuantMetrics(book.data, 5), [book.data]);
  const quantSeries = useRollingMarketSeries(book.data, metrics.data, 90);
  const latestSample = quantSeries[quantSeries.length - 1];
  const spreadSeries = quantSeries.map((p) => p.spreadBps);
  const imbalanceSeries = quantSeries.map((p) => p.imbalancePct);
  const eventRateSeries = quantSeries.map((p) => p.eventRate);

  return (
    <div className="px-6 py-8 sm:px-8">
      <PageHeader
        title="Dashboard"
        subtitle="Quant view of market data, execution, risk, and system health."
      />

      <section
        aria-label="Key metrics"
        className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4"
      >
        <MetricCard
          label="Mid price"
          value={quant ? formatPrice(quant.mid, { symbol: book.data?.symbol }) : '—'}
          sparkline={quantSeries.map((p) => p.mid)}
          helper={book.data?.symbol ?? 'BTC-USD'}
        />
        <MetricCard
          label="Spread"
          value={quant ? formatBps(quant.spreadBps, 2) : '—'}
          sparkline={spreadSeries}
          helper={quant ? formatPrice(quant.spread, { symbol: book.data?.symbol }) : '—'}
        />
        <MetricCard
          label="Top-5 imbalance"
          value={quant ? `${(quant.imbalance * 100).toFixed(1)}%` : '—'}
          sparkline={imbalanceSeries}
          helper="bid depth vs ask depth"
        />
        <MetricCard
          label="Feed events"
          value={formatCompact(metrics.data?.market_data_events_total)}
          helper={latestSample ? `${formatCompact(latestSample.eventRate)}/s` : '—'}
          sparkline={eventRateSeries}
        />
      </section>

      <section className="mt-6 grid grid-cols-1 gap-4 xl:grid-cols-[1.15fr_0.85fr]">
        <Card data-testid="quant-microstructure-card">
          <CardHeader className="flex-row items-center justify-between gap-3">
            <CardTitle>Quant microstructure</CardTitle>
            <Badge variant={metrics.data?.market_data_connected ? 'success' : 'outline'}>
              {metrics.data?.market_data_source ?? 'none'}
            </Badge>
          </CardHeader>
          <CardContent className="p-0">
            <QuantMetricStrip
              metrics={quant}
              symbol={book.data?.symbol ?? 'BTC-USD'}
              eventRate={latestSample?.eventRate}
            />
            <div className="px-4 py-3">
              <MicrostructureChart
                data={quantSeries}
                symbol={book.data?.symbol ?? 'BTC-USD'}
                height={292}
              />
            </div>
          </CardContent>
        </Card>

        <Card data-testid="depth-curve-card">
          <CardHeader className="flex-row items-center justify-between gap-3">
            <CardTitle>L2 depth curve</CardTitle>
            <span className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
              {book.dataUpdatedAt ? formatClock(new Date(book.dataUpdatedAt)) : ''}
            </span>
          </CardHeader>
          <CardContent>
            <DepthCurveChart book={book.data} height={324} />
          </CardContent>
        </Card>
      </section>

      <section className="mt-6 grid grid-cols-1 gap-4 lg:grid-cols-3">
        {/* Live activity */}
        <Card className="lg:col-span-2">
          <CardHeader className="flex-row items-center justify-between gap-2">
            <CardTitle>Live activity</CardTitle>
            <span className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
              {fills.dataUpdatedAt
                ? `updated ${formatRelativeTime(new Date(fills.dataUpdatedAt))}`
                : ''}
            </span>
          </CardHeader>
          <CardContent className="p-0">
            <ActivityFeed
              isLoading={fills.isLoading}
              isError={fills.isError}
              fills={fills.data?.fills ?? []}
            />
          </CardContent>
        </Card>

        {/* Side rail */}
        <div className="space-y-4">
          <Card>
            <CardHeader>
              <CardTitle>Market data</CardTitle>
            </CardHeader>
            <CardContent>
              <div className="space-y-3">
                <Row
                  label="Status"
                  value={
                    metrics.data ? (
                      metrics.data.market_data_connected ? (
                        <Badge variant="success">Connected</Badge>
                      ) : (
                        <Badge variant="outline">Disconnected</Badge>
                      )
                    ) : (
                      <Skeleton className="h-4 w-20" />
                    )
                  }
                />
                <Row label="Source" value={metrics.data?.market_data_source ?? '—'} />
                <Row label="Venue" value={metrics.data?.market_data_venue ?? '—'} />
                <Row label="Symbol" value={metrics.data?.market_data_symbol ?? '—'} />
                <Row
                  label="Events"
                  value={
                    metrics.data ? formatCompact(metrics.data.market_data_events_total ?? 0) : '—'
                  }
                />
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>Risk posture</CardTitle>
            </CardHeader>
            <CardContent>
              <div className="space-y-3">
                <Row
                  label="Kill switch"
                  value={
                    metrics.data ? (
                      metrics.data.kill_switch_on ? (
                        <Badge variant="danger">Halted</Badge>
                      ) : (
                        <Badge variant="success">Live</Badge>
                      )
                    ) : (
                      <Skeleton className="h-4 w-12" />
                    )
                  }
                />
                <Row
                  label="Active rules"
                  value={
                    rules.data
                      ? rules.data.rules.filter((r) => r.enabled).length
                      : '—'
                  }
                />
                <Row
                  label="Recent rejections"
                  value={
                    rejections.data ? rejections.data.rejections.length : '—'
                  }
                />
                <Row
                  label="Orders"
                  value={metrics.data ? formatCompact(metrics.data.orders_total) : '—'}
                />
                <Row
                  label="Fills"
                  value={metrics.data ? formatCompact(metrics.data.fills_total) : '—'}
                />
                <Row
                  label="p99 latency"
                  value={metrics.data ? formatMicros(metrics.data.p99_latency_us) : '—'}
                />
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>System health</CardTitle>
            </CardHeader>
            <CardContent>
              {system.isLoading ? (
                <div className="space-y-2">
                  {Array.from({ length: 3 }).map((_, i) => (
                    <Skeleton key={i} className="h-6 w-full" />
                  ))}
                </div>
              ) : system.data && system.data.services.length > 0 ? (
                <ul className="space-y-2">
                  {system.data.services.map((svc) => (
                    <li
                      key={svc.name}
                      className="flex items-center justify-between gap-3 text-[13px]"
                    >
                      <div className="flex items-center gap-2">
                        <span
                          className={cn(
                            'h-1.5 w-1.5 rounded-full',
                            svc.healthy ? 'bg-green-500' : 'bg-red-500',
                          )}
                          aria-label={svc.healthy ? 'Healthy' : 'Unhealthy'}
                        />
                        <span className="font-mono text-[12px] text-neutral-900 dark:text-neutral-100">
                          {svc.name}
                        </span>
                      </div>
                      <span className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
                        {svc.address}
                      </span>
                    </li>
                  ))}
                  <li className="mt-3 border-t border-neutral-100 pt-3 text-[11px] text-neutral-400 dark:border-neutral-900 dark:text-neutral-500">
                    version{' '}
                    <span className="font-mono text-neutral-600 dark:text-neutral-300">
                      {system.data.version}
                    </span>
                  </li>
                </ul>
              ) : (
                <Empty
                  size="sm"
                  icon={<Database className="h-4 w-4" />}
                  title="No service info"
                  description="Start the control-plane to populate."
                />
              )}
            </CardContent>
          </Card>
        </div>
      </section>
    </div>
  );
}

// -----------------------------------------------------------------------------

function Row({
  label,
  value,
}: {
  label: string;
  value: React.ReactNode;
}): React.ReactElement {
  return (
    <div className="flex items-center justify-between gap-3 text-[13px]">
      <span className="text-neutral-500 dark:text-neutral-400">{label}</span>
      <span className="font-mono tabular text-neutral-900 dark:text-neutral-100">{value}</span>
    </div>
  );
}

function ActivityFeed({
  isLoading,
  isError,
  fills,
}: {
  isLoading: boolean;
  isError: boolean;
  fills: Fill[];
}): React.ReactElement {
  if (isLoading) {
    return (
      <ul className="divide-y divide-neutral-100 dark:divide-neutral-900">
        {Array.from({ length: 8 }).map((_, i) => (
          <li key={i} className="flex items-center gap-3 px-5 py-3">
            <Skeleton className="h-3 w-16" />
            <Skeleton className="h-4 w-20" />
            <Skeleton className="h-3 flex-1" />
            <Skeleton className="h-3 w-12" />
          </li>
        ))}
      </ul>
    );
  }

  if (isError) {
    return (
      <Empty
        icon={<CircleAlert className="h-4 w-4" />}
        title="Could not load activity"
        description={
          <>
            The control-plane API is not reachable. Run{' '}
            <code className="rounded bg-neutral-100 px-1 font-mono text-[12px] dark:bg-neutral-900">
              make dev
            </code>{' '}
            from the repo root.
          </>
        }
      />
    );
  }

  if (fills.length === 0) {
    return (
      <Empty
        icon={<Receipt className="h-4 w-4" />}
        title="No fills yet"
        description="Once the matching engine starts producing fills, they will appear here."
      />
    );
  }

  return (
    <ul className="divide-y divide-neutral-100 dark:divide-neutral-900">
      {fills.map((f, i) => (
        <li
          key={`${f.ts}-${i}`}
          className="flex items-center justify-between gap-3 px-5 py-2.5"
        >
          <div className="flex items-center gap-3">
            <span className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400 sm:w-20">
              {formatClock(f.ts)}
            </span>
            {f.taker_side === 'buy' ? (
              <Badge variant="success">
                <ArrowUpRight className="h-2.5 w-2.5" /> Buy fill
              </Badge>
            ) : f.taker_side === 'sell' ? (
              <Badge variant="danger">
                <ArrowDownRight className="h-2.5 w-2.5" /> Sell fill
              </Badge>
            ) : (
              <Badge>Fill</Badge>
            )}
          </div>
          <div className="flex items-center gap-3 text-[12px]">
            <span className="font-mono text-neutral-700 dark:text-neutral-300">
              {f.qty?.toLocaleString(undefined, { maximumFractionDigits: 4 })}{' '}
              <span className="text-neutral-400 dark:text-neutral-500">@</span>{' '}
              {f.price?.toLocaleString(undefined, { maximumFractionDigits: 2 })}
            </span>
            {f.symbol ? (
              <span className="hidden font-mono text-[11px] text-neutral-500 dark:text-neutral-400 sm:inline">
                {f.symbol}
              </span>
            ) : null}
            <Clock
              className="hidden h-3 w-3 shrink-0 text-neutral-400 dark:text-neutral-600 sm:inline"
              aria-hidden
            />
          </div>
        </li>
      ))}
    </ul>
  );
}
