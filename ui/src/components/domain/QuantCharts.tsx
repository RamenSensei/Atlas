import * as React from 'react';
import {
  Area,
  AreaChart,
  CartesianGrid,
  Line,
  LineChart,
  ReferenceLine,
  Tooltip as RTooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { ChartFrame } from '@/components/domain/ChartFrame';
import { Empty } from '@/components/ui/empty';
import {
  formatBps,
  formatCompact,
  formatNumber,
  formatPrice,
  formatQty,
} from '@/lib/format';
import type { BookSnapshot, MetricsSummary } from '@/lib/types';

export interface BookQuantMetrics {
  bestBid: number;
  bestAsk: number;
  mid: number;
  spread: number;
  spreadBps: number;
  microprice: number;
  imbalance: number;
  bidDepth: number;
  askDepth: number;
  bidNotional: number;
  askNotional: number;
}

export interface MarketSeriesPoint extends BookQuantMetrics {
  ts: number;
  label: string;
  eventsTotal: number;
  eventRate: number;
  imbalancePct: number;
}

interface DepthPoint {
  distanceBps: number;
  bidCum?: number;
  askCum?: number;
}

export function computeBookQuantMetrics(
  book?: BookSnapshot,
  depth = 5,
): BookQuantMetrics | null {
  const bids = book?.bids.slice(0, depth) ?? [];
  const asks = book?.asks.slice(0, depth) ?? [];
  const bestBid = bids[0];
  const bestAsk = asks[0];
  if (!bestBid || !bestAsk) return null;

  const mid = (bestBid[0] + bestAsk[0]) / 2;
  const spread = bestAsk[0] - bestBid[0];
  const bidDepth = bids.reduce((sum, [, qty]) => sum + qty, 0);
  const askDepth = asks.reduce((sum, [, qty]) => sum + qty, 0);
  const bidNotional = bids.reduce((sum, [price, qty]) => sum + price * qty, 0);
  const askNotional = asks.reduce((sum, [price, qty]) => sum + price * qty, 0);
  const depthTotal = bidDepth + askDepth;
  const imbalance = depthTotal > 0 ? (bidDepth - askDepth) / depthTotal : 0;
  const topQtyTotal = bestBid[1] + bestAsk[1];
  const microprice =
    topQtyTotal > 0
      ? (bestAsk[0] * bestBid[1] + bestBid[0] * bestAsk[1]) / topQtyTotal
      : mid;

  return {
    bestBid: bestBid[0],
    bestAsk: bestAsk[0],
    mid,
    spread,
    spreadBps: mid > 0 ? (spread / mid) * 10_000 : 0,
    microprice,
    imbalance,
    bidDepth,
    askDepth,
    bidNotional,
    askNotional,
  };
}

export function useRollingMarketSeries(
  book?: BookSnapshot,
  metrics?: MetricsSummary,
  limit = 90,
): MarketSeriesPoint[] {
  const [series, setSeries] = React.useState<MarketSeriesPoint[]>([]);

  React.useEffect(() => {
    const quant = computeBookQuantMetrics(book, 5);
    if (!book || !quant) return;

    const now = Date.now();
    const eventsTotal = metrics?.market_data_events_total ?? 0;
    setSeries((prev) => {
      const last = prev[prev.length - 1];
      if (last && now - last.ts < 250 && last.eventsTotal === eventsTotal) return prev;
      const elapsedSeconds = last ? Math.max(0.001, (now - last.ts) / 1000) : 0;
      const eventRate =
        last && eventsTotal >= last.eventsTotal
          ? (eventsTotal - last.eventsTotal) / elapsedSeconds
          : 0;
      const point: MarketSeriesPoint = {
        ...quant,
        ts: now,
        label: new Date(now).toLocaleTimeString([], {
          hour12: false,
          hour: '2-digit',
          minute: '2-digit',
          second: '2-digit',
        }),
        eventsTotal,
        eventRate,
        imbalancePct: quant.imbalance * 100,
      };
      return [...prev, point].slice(-limit);
    });
  }, [book, metrics?.market_data_events_total, limit]);

  return series;
}

export function QuantMetricStrip({
  metrics,
  symbol,
  eventRate,
}: {
  metrics: BookQuantMetrics | null;
  symbol: string;
  eventRate?: number;
}): React.ReactElement {
  const cells = [
    {
      label: 'Mid',
      value: metrics ? formatPrice(metrics.mid, { symbol }) : '—',
    },
    {
      label: 'Microprice',
      value: metrics ? formatPrice(metrics.microprice, { symbol }) : '—',
    },
    {
      label: 'Spread',
      value: metrics ? formatBps(metrics.spreadBps, 2) : '—',
    },
    {
      label: 'Imbalance',
      value: metrics ? `${(metrics.imbalance * 100).toFixed(1)}%` : '—',
    },
    {
      label: 'Top-5 depth',
      value: metrics ? `${formatQty(metrics.bidDepth)} / ${formatQty(metrics.askDepth)}` : '—',
    },
    {
      label: 'Events/s',
      value: eventRate != null ? formatCompact(eventRate) : '—',
    },
  ];

  return (
    <div className="grid grid-cols-2 border-b border-neutral-100 text-[12px] dark:border-neutral-900 sm:grid-cols-3 xl:grid-cols-6">
      {cells.map((cell) => (
        <div
          key={cell.label}
          className="border-r border-neutral-100 px-4 py-3 last:border-r-0 dark:border-neutral-900"
        >
          <div className="text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
            {cell.label}
          </div>
          <div className="mt-1 truncate font-mono text-[13px] text-neutral-900 dark:text-neutral-100">
            {cell.value}
          </div>
        </div>
      ))}
    </div>
  );
}

export function MicrostructureChart({
  data,
  symbol,
  height = 280,
}: {
  data: MarketSeriesPoint[];
  symbol: string;
  height?: number;
}): React.ReactElement {
  if (data.length < 2) {
    return (
      <Empty
        size="sm"
        title="Collecting samples"
        description="Waiting for live book and feed metrics."
      />
    );
  }

  return (
    <ChartFrame height={height} className="px-1 text-neutral-600 dark:text-neutral-300">
      {({ width }) => (
        <LineChart
          width={width}
          height={height}
          data={data}
          margin={{ top: 12, right: 10, bottom: 8, left: 0 }}
        >
          <CartesianGrid strokeDasharray="2 2" />
          <XAxis
            dataKey="label"
            tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.55 }}
            minTickGap={24}
          />
          <YAxis
            yAxisId="price"
            domain={['auto', 'auto']}
            tickFormatter={(v) => formatPrice(Number(v), { symbol })}
            tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.55 }}
            width={78}
          />
          <YAxis
            yAxisId="signal"
            orientation="right"
            tickFormatter={(v) => Number(v).toFixed(1)}
            tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.55 }}
            width={44}
          />
          <RTooltip
            formatter={(value: unknown, name: unknown) => {
              const key = String(name);
              const numeric = Number(value ?? 0);
              if (key === 'Mid' || key === 'Microprice') {
                return [formatPrice(numeric, { symbol }), key];
              }
              if (key === 'Spread bps') return [formatBps(numeric, 2), key];
              if (key === 'Imbalance %') return [`${numeric.toFixed(2)}%`, key];
              return [formatNumber(numeric), key];
            }}
          />
          <Line
            yAxisId="price"
            type="monotone"
            dataKey="mid"
            name="Mid"
            stroke="#0ea5e9"
            strokeWidth={1.5}
            dot={false}
            isAnimationActive={false}
          />
          <Line
            yAxisId="price"
            type="monotone"
            dataKey="microprice"
            name="Microprice"
            stroke="#22c55e"
            strokeWidth={1.5}
            dot={false}
            isAnimationActive={false}
          />
          <Line
            yAxisId="signal"
            type="monotone"
            dataKey="spreadBps"
            name="Spread bps"
            stroke="#f59e0b"
            strokeWidth={1.4}
            dot={false}
            isAnimationActive={false}
          />
          <Line
            yAxisId="signal"
            type="monotone"
            dataKey="imbalancePct"
            name="Imbalance %"
            stroke="#ef4444"
            strokeWidth={1.2}
            dot={false}
            isAnimationActive={false}
          />
        </LineChart>
      )}
    </ChartFrame>
  );
}

export function DepthCurveChart({
  book,
  height = 280,
}: {
  book?: BookSnapshot;
  height?: number;
}): React.ReactElement {
  const curve = React.useMemo(() => buildDepthCurve(book), [book]);

  if (curve.length < 2) {
    return (
      <Empty
        size="sm"
        title="No depth curve"
        description="Waiting for a two-sided order book."
      />
    );
  }

  return (
    <ChartFrame height={height} className="px-1 text-neutral-600 dark:text-neutral-300">
      {({ width }) => (
        <AreaChart
          width={width}
          height={height}
          data={curve}
          margin={{ top: 12, right: 10, bottom: 8, left: 0 }}
        >
          <defs>
            <linearGradient id="depthBid" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="#22c55e" stopOpacity={0.3} />
              <stop offset="100%" stopColor="#22c55e" stopOpacity={0.02} />
            </linearGradient>
            <linearGradient id="depthAsk" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="#ef4444" stopOpacity={0.3} />
              <stop offset="100%" stopColor="#ef4444" stopOpacity={0.02} />
            </linearGradient>
          </defs>
          <CartesianGrid strokeDasharray="2 2" />
          <XAxis
            dataKey="distanceBps"
            type="number"
            domain={['auto', 'auto']}
            tickFormatter={(v) => `${Number(v).toFixed(0)}`}
            tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.55 }}
          />
          <YAxis
            tickFormatter={(v) => formatCompact(Number(v))}
            tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.55 }}
            width={54}
          />
          <ReferenceLine x={0} stroke="currentColor" strokeOpacity={0.35} />
          <RTooltip
            formatter={(value: unknown, name: unknown) => [
              formatQty(Number(value ?? 0)),
              String(name) === 'bidCum' ? 'Bid cum' : 'Ask cum',
            ]}
            labelFormatter={(v) => `${Number(v).toFixed(2)} bps`}
          />
          <Area
            type="monotone"
            dataKey="bidCum"
            stroke="#22c55e"
            strokeWidth={1.5}
            fill="url(#depthBid)"
            connectNulls
            isAnimationActive={false}
          />
          <Area
            type="monotone"
            dataKey="askCum"
            stroke="#ef4444"
            strokeWidth={1.5}
            fill="url(#depthAsk)"
            connectNulls
            isAnimationActive={false}
          />
        </AreaChart>
      )}
    </ChartFrame>
  );
}

function buildDepthCurve(book?: BookSnapshot, depth = 30): DepthPoint[] {
  const quant = computeBookQuantMetrics(book, 1);
  if (!book || !quant || quant.mid <= 0) return [];

  const points: DepthPoint[] = [];
  let bidCum = 0;
  for (const [price, qty] of book.bids.slice(0, depth)) {
    bidCum += qty;
    points.push({
      distanceBps: ((price - quant.mid) / quant.mid) * 10_000,
      bidCum,
    });
  }

  let askCum = 0;
  for (const [price, qty] of book.asks.slice(0, depth)) {
    askCum += qty;
    points.push({
      distanceBps: ((price - quant.mid) / quant.mid) * 10_000,
      askCum,
    });
  }

  return points.sort((a, b) => a.distanceBps - b.distanceBps);
}
