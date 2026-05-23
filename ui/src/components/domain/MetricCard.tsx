import * as React from 'react';
import { ArrowDownRight, ArrowUpRight, Minus } from 'lucide-react';
import { Sparkline } from './Sparkline';
import { cn } from '@/lib/cn';
import { deltaSign } from '@/lib/format';

export interface MetricCardProps {
  label: string;
  value: React.ReactNode;
  unit?: string;
  sparkline?: number[];
  delta?: number | null;
  /** Rendered after the delta — e.g. "vs prev hour". */
  deltaSuffix?: string;
  className?: string;
  /** Optional secondary line under the value. */
  helper?: React.ReactNode;
}

export function MetricCard({
  label,
  value,
  unit,
  sparkline,
  delta,
  deltaSuffix = 'vs prev',
  className,
  helper,
}: MetricCardProps): React.ReactElement {
  const sign = deltaSign(delta);

  return (
    <div
      className={cn(
        'flex flex-col justify-between rounded-lg border border-neutral-200 bg-white p-5 transition-colors duration-150',
        'dark:border-neutral-800 dark:bg-neutral-950',
        className,
      )}
    >
      <div className="flex items-start justify-between gap-3">
        <p className="text-[11px] font-medium uppercase tracking-[0.1em] text-neutral-500 dark:text-neutral-400">
          {label}
        </p>
        {delta != null && Number.isFinite(delta) ? <DeltaPill value={delta} sign={sign} /> : null}
      </div>

      <div className="mt-3 flex items-baseline gap-1.5">
        <span className="display text-[26px] font-semibold leading-none tracking-tight text-neutral-900 dark:text-neutral-100">
          {value}
        </span>
        {unit ? (
          <span className="text-[12px] font-medium text-neutral-500 dark:text-neutral-400">{unit}</span>
        ) : null}
      </div>

      {helper ? (
        <p className="mt-1 text-[12px] text-neutral-500 dark:text-neutral-400">{helper}</p>
      ) : null}

      <div className="mt-4">
        {sparkline && sparkline.length > 0 ? (
          <Sparkline
            data={sparkline}
            intent={sign === 'flat' ? 'flat' : sign === 'up' ? 'up' : 'down'}
            height={40}
          />
        ) : (
          <div className="h-10 text-[11px] font-mono uppercase tracking-[0.1em] text-neutral-400 dark:text-neutral-600">
            no data
          </div>
        )}
        {delta != null && Number.isFinite(delta) ? (
          <p className="mt-2 text-[11px] text-neutral-400 dark:text-neutral-500">{deltaSuffix}</p>
        ) : null}
      </div>
    </div>
  );
}

function DeltaPill({
  value,
  sign,
}: {
  value: number;
  sign: 'up' | 'down' | 'flat';
}): React.ReactElement {
  const formatted = `${value > 0 ? '+' : ''}${value.toFixed(1)}%`;
  return (
    <span
      className={cn(
        'inline-flex items-center gap-0.5 rounded px-1.5 py-0.5 text-[10px] font-mono font-medium',
        sign === 'up' && 'bg-green-50 text-green-700 dark:bg-green-950/40 dark:text-green-400',
        sign === 'down' && 'bg-red-50 text-red-700 dark:bg-red-950/40 dark:text-red-400',
        sign === 'flat' &&
          'bg-neutral-100 text-neutral-500 dark:bg-neutral-900 dark:text-neutral-400',
      )}
    >
      {sign === 'up' && <ArrowUpRight className="h-2.5 w-2.5" aria-hidden />}
      {sign === 'down' && <ArrowDownRight className="h-2.5 w-2.5" aria-hidden />}
      {sign === 'flat' && <Minus className="h-2.5 w-2.5" aria-hidden />}
      <span className="tabular">{formatted}</span>
    </span>
  );
}
