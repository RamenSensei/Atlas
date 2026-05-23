import * as React from 'react';
import { cn } from '@/lib/cn';
import { formatPrice, formatQty } from '@/lib/format';
import type { BookSnapshot, DepthLevel } from '@/lib/types';
import { Empty } from '@/components/ui/empty';
import { LayoutGrid } from 'lucide-react';

interface BookLadderProps {
  data?: BookSnapshot;
  isLoading?: boolean;
  /** Limit how many levels to show on each side. */
  levels?: number;
  className?: string;
}

export function BookLadder({
  data,
  isLoading,
  levels = 14,
  className,
}: BookLadderProps): React.ReactElement {
  if (isLoading) {
    return (
      <div className={cn('p-1', className)}>
        <SkeletonLadder levels={levels} />
      </div>
    );
  }

  if (!data) {
    return (
      <Empty
        icon={<LayoutGrid className="h-4 w-4" />}
        title="No book data"
        description="Could not load the order-book snapshot."
        size="sm"
      />
    );
  }

  const asks = data.asks.slice(0, levels).reverse(); // bottom-up display
  const bids = data.bids.slice(0, levels);

  // Compute max qty across both sides for the depth bar scale.
  const max = Math.max(
    0,
    ...asks.map((l) => l[1]),
    ...bids.map((l) => l[1]),
  ) || 1;

  const bestBid = bids[0]?.[0];
  const bestAsk = asks[asks.length - 1]?.[0];
  const spread = bestBid != null && bestAsk != null ? bestAsk - bestBid : null;
  const spreadBps =
    bestBid != null && bestAsk != null && bestBid > 0
      ? ((bestAsk - bestBid) / ((bestAsk + bestBid) / 2)) * 10000
      : null;

  return (
    <div className={cn('flex flex-col font-mono text-[12px]', className)}>
      <div className="grid grid-cols-3 border-b border-neutral-200 px-3 py-2 text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:border-neutral-800 dark:text-neutral-400">
        <span className="text-left">Price</span>
        <span className="text-right">Size</span>
        <span className="text-right">Cum.</span>
      </div>

      {/* Asks (sells), price-descending so the spread sits in the middle. */}
      <Side
        rows={asks}
        side="ask"
        max={max}
        symbol={data.symbol}
      />

      <SpreadRow spread={spread} spreadBps={spreadBps} symbol={data.symbol} />

      {/* Bids (buys). */}
      <Side
        rows={bids}
        side="bid"
        max={max}
        symbol={data.symbol}
      />
    </div>
  );
}

function Side({
  rows,
  side,
  max,
  symbol,
}: {
  rows: DepthLevel[];
  side: 'bid' | 'ask';
  max: number;
  symbol: string;
}): React.ReactElement {
  // Cumulative qty (top-of-book first).
  const orderedForCum =
    side === 'ask' ? [...rows].reverse() : rows;
  const cumMap = new Map<number, number>();
  let running = 0;
  for (const [p, q] of orderedForCum) {
    running += q;
    cumMap.set(p, running);
  }

  return (
    <ul className="divide-y divide-neutral-100 dark:divide-neutral-900">
      {rows.map(([price, qty]) => {
        const cum = cumMap.get(price) ?? qty;
        const widthPct = Math.min(100, (qty / max) * 100);
        return (
          <li
            key={`${side}-${price}`}
            className="relative grid grid-cols-3 px-3 py-1 text-right tabular hover:bg-neutral-50/60 dark:hover:bg-neutral-900/40"
          >
            <span
              aria-hidden
              className={cn(
                'pointer-events-none absolute inset-y-0 right-0',
                side === 'ask'
                  ? 'bg-red-500/[0.07] dark:bg-red-500/[0.08]'
                  : 'bg-green-500/[0.07] dark:bg-green-500/[0.08]',
              )}
              style={{ width: `${widthPct}%` }}
            />
            <span
              className={cn(
                'relative z-10 text-left',
                side === 'ask'
                  ? 'text-red-600 dark:text-red-400'
                  : 'text-green-600 dark:text-green-400',
              )}
            >
              {formatPrice(price, { symbol })}
            </span>
            <span className="relative z-10 text-neutral-700 dark:text-neutral-300">
              {formatQty(qty)}
            </span>
            <span className="relative z-10 text-neutral-400 dark:text-neutral-600">
              {formatQty(cum)}
            </span>
          </li>
        );
      })}
    </ul>
  );
}

function SpreadRow({
  spread,
  spreadBps,
  symbol,
}: {
  spread: number | null;
  spreadBps: number | null;
  symbol: string;
}): React.ReactElement {
  return (
    <div className="flex items-center justify-between border-y border-neutral-200 bg-neutral-50/60 px-3 py-1.5 text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:border-neutral-800 dark:bg-neutral-900/30 dark:text-neutral-400">
      <span>Spread</span>
      <span className="font-mono normal-case tracking-normal">
        {spread != null ? (
          <>
            <span className="text-neutral-700 dark:text-neutral-300">
              {formatPrice(spread, { symbol })}
            </span>
            <span className="ml-2 text-neutral-400 dark:text-neutral-500">
              {spreadBps != null ? `${spreadBps.toFixed(1)} bps` : ''}
            </span>
          </>
        ) : (
          <span className="text-neutral-400 dark:text-neutral-600">—</span>
        )}
      </span>
    </div>
  );
}

function SkeletonLadder({ levels }: { levels: number }): React.ReactElement {
  return (
    <div className="space-y-1 p-2">
      {Array.from({ length: levels * 2 + 1 }).map((_, i) => (
        <div
          key={i}
          className="h-5 animate-pulse rounded bg-neutral-100 dark:bg-neutral-900"
        />
      ))}
    </div>
  );
}
