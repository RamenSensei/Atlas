import * as React from 'react';
import { Area, AreaChart, ResponsiveContainer } from 'recharts';
import { cn } from '@/lib/cn';

interface SparklineProps {
  data: number[];
  className?: string;
  /** "up" => green stroke, "down" => red, "flat" => neutral. */
  intent?: 'up' | 'down' | 'flat';
  height?: number;
}

const STROKE: Record<NonNullable<SparklineProps['intent']>, string> = {
  up: '#22c55e',
  down: '#ef4444',
  flat: '#a3a3a3', // neutral-400; works in both light and dark sufficiently
};

export function Sparkline({
  data,
  className,
  intent = 'flat',
  height = 40,
}: SparklineProps): React.ReactElement {
  // Unique gradient id so multiple sparklines on the same page don't share fills.
  // useId can produce colons which are invalid in SVG `id` attributes — strip them.
  const rawId = React.useId();
  const gradId = `spark-${rawId.replace(/:/g, '')}-${intent}`;
  const points = React.useMemo(
    () => data.map((value, i) => ({ i, value })),
    [data],
  );

  if (data.length < 2) {
    return (
      <div
        aria-hidden
        className={cn('w-full text-neutral-300 dark:text-neutral-700', className)}
        style={{ height }}
      />
    );
  }

  const stroke = STROKE[intent];

  return (
    <div
      aria-hidden
      className={cn(
        'w-full text-neutral-400 dark:text-neutral-600',
        className,
      )}
      style={{ height }}
    >
      <ResponsiveContainer width="100%" height="100%" minWidth={1} minHeight={1}>
        <AreaChart data={points} margin={{ top: 2, right: 0, bottom: 2, left: 0 }}>
          <defs>
            <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor={stroke} stopOpacity={0.32} />
              <stop offset="100%" stopColor={stroke} stopOpacity={0} />
            </linearGradient>
          </defs>
          <Area
            type="monotone"
            dataKey="value"
            stroke={stroke}
            strokeWidth={1.5}
            fill={`url(#${gradId})`}
            fillOpacity={1}
            isAnimationActive={false}
          />
        </AreaChart>
      </ResponsiveContainer>
    </div>
  );
}
