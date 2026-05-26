import * as React from 'react';
import { useQuery } from '@tanstack/react-query';
import { CircleAlert, Radio, Trash2 } from 'lucide-react';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { BookLadder } from '@/components/domain/BookLadder';
import { ExecutionPlanner } from '@/components/domain/ExecutionPlanner';
import { OrderForm } from '@/components/domain/OrderForm';
import { PageHeader } from '@/components/domain/PageHeader';
import { QuantOpsPanel } from '@/components/domain/QuantOpsPanel';
import { DataTable, type Column } from '@/components/domain/DataTable';
import {
  DepthCurveChart,
  MicrostructureChart,
  QuantMetricStrip,
  computeBookQuantMetrics,
  useRollingMarketSeries,
} from '@/components/domain/QuantCharts';
import { Empty } from '@/components/ui/empty';
import { Tooltip } from '@/components/ui/tooltip';
import { api } from '@/lib/api';
import { formatClock, formatPrice, formatQty, truncateId } from '@/lib/format';
import { useDocumentTitle } from '@/lib/hooks/useDocumentTitle';
import { useLocalStorageState } from '@/lib/hooks/useLocalStorageState';
import { cn } from '@/lib/cn';
import type { Fill, PlaceOrderRequest, PlaceOrderResponse } from '@/lib/types';

const SYMBOLS = ['BTC-USD'] as const;

interface PlacedRow {
  request: PlaceOrderRequest;
  response: PlaceOrderResponse;
  placedAt: number;
}

type ActivityTab = 'recent' | 'mine';

function reviveSymbol(value: unknown): string {
  return typeof value === 'string' && SYMBOLS.includes(value as (typeof SYMBOLS)[number])
    ? value
    : 'BTC-USD';
}

function reviveActivityTab(value: unknown): ActivityTab {
  return value === 'mine' ? 'mine' : 'recent';
}

function revivePlacedRows(value: unknown): PlacedRow[] {
  if (!Array.isArray(value)) return [];
  return value.filter(isPlacedRow).slice(0, 30);
}

function isPlacedRow(value: unknown): value is PlacedRow {
  if (!value || typeof value !== 'object') return false;
  const row = value as Partial<PlacedRow>;
  return (
    typeof row.placedAt === 'number' &&
    !!row.request &&
    typeof row.request === 'object' &&
    typeof row.request.symbol === 'string' &&
    (row.request.side === 'buy' || row.request.side === 'sell') &&
    typeof row.request.qty === 'number' &&
    !!row.response &&
    typeof row.response === 'object' &&
    typeof row.response.order_id === 'string' &&
    typeof row.response.status === 'string'
  );
}

export function TradingPage(): React.ReactElement {
  useDocumentTitle('Trading');
  const [symbol, setSymbol] = useLocalStorageState<string>('atlas:trading:symbol', 'BTC-USD', {
    revive: reviveSymbol,
  });
  const [activityTab, setActivityTab] = useLocalStorageState<ActivityTab>(
    'atlas:trading:activity-tab',
    'recent',
    { revive: reviveActivityTab },
  );
  const [placed, setPlaced] = useLocalStorageState<PlacedRow[]>(
    'atlas:trading:placed-orders',
    [],
    { revive: revivePlacedRows },
  );

  const book = useQuery({
    queryKey: ['book-snapshot', symbol, 50],
    queryFn: ({ signal }) => api.bookSnapshot(symbol, 50, { signal }),
    refetchInterval: 1500,
    refetchOnMount: 'always',
  });

  const fills = useQuery({
    queryKey: ['recent-fills', 30, symbol],
    queryFn: ({ signal }) => api.recentFills(30, { signal }),
    refetchInterval: 2000,
  });

  const metrics = useQuery({
    queryKey: ['metrics-summary-trading'],
    queryFn: ({ signal }) => api.metricsSummary({ signal }),
    refetchInterval: 5000,
  });

  const liveOk = !book.isError && !!book.data;
  const feedSource = metrics.data?.market_data_source ?? 'none';
  const feedVenue = metrics.data?.market_data_venue ?? 'unknown';
  const feedConnected = metrics.data?.market_data_connected ?? false;
  const quant = React.useMemo(() => computeBookQuantMetrics(book.data, 5), [book.data]);
  const quantSeries = useRollingMarketSeries(book.data, metrics.data, 90);
  const latestSample = quantSeries[quantSeries.length - 1];

  const handlePlaced = React.useCallback(
    (response: PlaceOrderResponse, request: PlaceOrderRequest) => {
      setPlaced((prev) => [{ request, response, placedAt: Date.now() }, ...prev].slice(0, 30));
    },
    [setPlaced],
  );
  const clearPlaced = React.useCallback(() => setPlaced([]), [setPlaced]);

  return (
    <div className="px-6 py-8 sm:px-8">
      <PageHeader
        title="Trading"
        subtitle="Order entry, depth, and live execution."
        actions={
          <div className="flex items-center gap-2">
            <span className="hidden text-[11px] uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400 sm:inline">
              Symbol
            </span>
            <Select value={symbol} onValueChange={setSymbol}>
              <SelectTrigger className="w-[136px]" data-testid="trading-symbol-trigger">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {SYMBOLS.map((s) => (
                  <SelectItem key={s} value={s} data-testid={`trading-symbol-${s}`}>
                    {s}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <Badge variant={liveOk ? 'success' : 'outline'}>
              <span
                className={cn(
                  'h-1.5 w-1.5 rounded-full',
                  liveOk ? 'animate-pulse-dot bg-green-500' : 'bg-neutral-400',
                )}
              />
              {liveOk ? 'Live' : 'Offline'}
            </Badge>
            <Badge
              variant={feedConnected ? 'success' : 'outline'}
              className="hidden font-mono text-[11px] md:inline-flex"
            >
              <Radio className="h-3 w-3" />
              {feedSource}/{feedVenue}
            </Badge>
          </div>
        }
      />

      <div className="grid grid-cols-1 gap-4 md:grid-cols-12">
        {/* Book ladder */}
        <Card className="md:col-span-5">
          <CardHeader className="flex-row items-center justify-between gap-2">
            <CardTitle>Order book · {symbol}</CardTitle>
            {book.dataUpdatedAt ? (
              <span className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
                {formatClock(new Date(book.dataUpdatedAt))}
              </span>
            ) : null}
          </CardHeader>
          <CardContent className="p-0">
            {book.isError ? (
              <Empty
                icon={<CircleAlert className="h-4 w-4" />}
                title="No live book"
                description={
                  <>
                    The control-plane is not reachable. Run{' '}
                    <code className="rounded bg-neutral-100 px-1 font-mono text-[12px] dark:bg-neutral-900">
                      make dev
                    </code>{' '}
                    to start the local stack.
                  </>
                }
                size="sm"
              />
            ) : (
              <BookLadder data={book.data} isLoading={book.isLoading} levels={14} />
            )}
          </CardContent>
        </Card>

        {/* Order entry */}
        <Card className="md:col-span-4">
          <CardHeader>
            <CardTitle>Place order</CardTitle>
          </CardHeader>
          <CardContent>
            <OrderForm symbol={symbol} onSubmitted={handlePlaced} />
          </CardContent>
        </Card>

        {/* Recent / mine */}
        <Card className="md:col-span-3">
          <CardHeader className="pb-0">
            <Tabs value={activityTab} onValueChange={(value) => setActivityTab(value as ActivityTab)}>
              <TabsList>
                <TabsTrigger value="recent" data-testid="trading-tab-recent">
                  Recent
                </TabsTrigger>
                <TabsTrigger value="mine" data-testid="trading-tab-mine">
                  Submitted
                </TabsTrigger>
              </TabsList>
              <TabsContent value="recent" className="mt-3">
                <RecentFillsList fills={fills.data?.fills ?? []} isLoading={fills.isLoading} />
              </TabsContent>
              <TabsContent value="mine" className="mt-3">
                <div className="mb-2 flex justify-end">
                  <Tooltip content="Clear submitted order ledger" side="bottom">
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon"
                      disabled={placed.length === 0}
                      onClick={clearPlaced}
                      data-testid="clear-submitted-orders"
                      aria-label="Clear submitted orders"
                      className="h-7 w-7"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </Button>
                  </Tooltip>
                </div>
                <YourOrdersList rows={placed} />
              </TabsContent>
            </Tabs>
          </CardHeader>
          <CardContent />
        </Card>
      </div>

      <section className="mt-4">
        <ExecutionPlanner symbol={symbol} />
      </section>

      <section className="mt-4">
        <QuantOpsPanel />
      </section>

      <section className="mt-4 grid grid-cols-1 gap-4 xl:grid-cols-[1.15fr_0.85fr]">
        <Card data-testid="trading-quant-card">
          <CardHeader className="flex-row items-center justify-between gap-3">
            <CardTitle>Quant microstructure</CardTitle>
            <span className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
              {latestSample ? `${latestSample.eventRate.toFixed(0)} ev/s` : ''}
            </span>
          </CardHeader>
          <CardContent className="p-0">
            <QuantMetricStrip
              metrics={quant}
              symbol={symbol}
              eventRate={latestSample?.eventRate}
            />
            <div className="px-4 py-3">
              <MicrostructureChart data={quantSeries} symbol={symbol} height={260} />
            </div>
          </CardContent>
        </Card>

        <Card data-testid="trading-depth-curve-card">
          <CardHeader className="flex-row items-center justify-between gap-3">
            <CardTitle>L2 depth curve</CardTitle>
            <span className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
              {book.dataUpdatedAt ? formatClock(new Date(book.dataUpdatedAt)) : ''}
            </span>
          </CardHeader>
          <CardContent>
            <DepthCurveChart book={book.data} height={292} />
          </CardContent>
        </Card>
      </section>
    </div>
  );
}

function RecentFillsList({
  fills,
  isLoading,
}: {
  fills: Fill[];
  isLoading: boolean;
}): React.ReactElement {
  if (isLoading) {
    return (
      <div className="space-y-2 px-1 py-2">
        {Array.from({ length: 8 }).map((_, i) => (
          <div key={i} className="h-7 animate-pulse rounded bg-neutral-100 dark:bg-neutral-900" />
        ))}
      </div>
    );
  }
  if (fills.length === 0) {
    return (
      <Empty
        size="sm"
        title="No fills"
        description="Fills will appear once the matching engine processes orders."
      />
    );
  }
  return (
    <ul className="-mx-3 max-h-[420px] overflow-y-auto px-3 font-mono text-[12px]">
      {fills.map((f, i) => (
        <li
          key={i}
          className="flex items-center justify-between gap-2 py-1 text-[12px]"
        >
          <span className="text-neutral-500 dark:text-neutral-400">{formatClock(f.ts)}</span>
          <span
            className={cn(
              f.taker_side === 'buy'
                ? 'text-green-600 dark:text-green-400'
                : f.taker_side === 'sell'
                ? 'text-red-600 dark:text-red-400'
                : 'text-neutral-700 dark:text-neutral-300',
            )}
          >
            {formatPrice(f.price)}
          </span>
          <span className="text-neutral-500 dark:text-neutral-400">{formatQty(f.qty)}</span>
        </li>
      ))}
    </ul>
  );
}

function YourOrdersList({ rows }: { rows: PlacedRow[] }): React.ReactElement {
  const columns: Column<PlacedRow>[] = [
    {
      key: 'time',
      header: 'Time',
      align: 'left',
      cell: (r) => (
        <span className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
          {formatClock(new Date(r.placedAt))}
        </span>
      ),
    },
    {
      key: 'side',
      header: 'Side',
      align: 'left',
      cell: (r) =>
        r.request.side === 'buy' ? (
          <Badge variant="success">BUY</Badge>
        ) : (
          <Badge variant="danger">SELL</Badge>
        ),
    },
    {
      key: 'qty',
      header: 'Qty',
      align: 'right',
      cell: (r) => (
        <span className="font-mono text-[12px]">{formatQty(r.request.qty)}</span>
      ),
    },
    {
      key: 'price',
      header: 'Price',
      align: 'right',
      cell: (r) => (
        <span className="font-mono text-[12px]">
          {r.request.price != null ? formatPrice(r.request.price) : '—'}
        </span>
      ),
    },
    {
      key: 'id',
      header: 'Id',
      align: 'right',
      cell: (r) => (
        <span className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
          {truncateId(r.response.order_id)}
        </span>
      ),
    },
  ];

  return (
    <DataTable
      rows={rows}
      columns={columns}
      rowKey={(r, i) => `${r.response.order_id}-${i}`}
      bordered={false}
      emptyTitle="No submitted orders"
      emptyDescription="Submit an order to record it in this browser."
    />
  );
}
