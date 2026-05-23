import * as React from 'react';
import { useQuery } from '@tanstack/react-query';
import { api } from '@/lib/api';
import { cn } from '@/lib/cn';

export function KillSwitchBadge(): React.ReactElement {
  const { data, isLoading, isError } = useQuery({
    queryKey: ['metrics-summary-killswitch'],
    queryFn: ({ signal }) => api.metricsSummary({ signal }),
    refetchInterval: 5000,
    retry: 1,
  });

  if (isLoading) {
    return (
      <span className="inline-flex items-center gap-1.5 rounded-full border border-neutral-200 bg-white px-2 py-0.5 text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:border-neutral-800 dark:bg-neutral-950 dark:text-neutral-400">
        <span className="h-1.5 w-1.5 animate-pulse-dot rounded-full bg-neutral-400" />
        Checking
      </span>
    );
  }

  if (isError || !data) {
    return (
      <span className="inline-flex items-center gap-1.5 rounded-full border border-neutral-300 bg-white px-2 py-0.5 text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-600 dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-400">
        <span className="h-1.5 w-1.5 rounded-full bg-neutral-400" />
        Offline
      </span>
    );
  }

  const halted = data.kill_switch_on === true;
  return (
    <span
      role="status"
      aria-live="polite"
      className={cn(
        'inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5 text-[10px] font-semibold uppercase tracking-[0.08em]',
        halted
          ? 'border-red-500/30 bg-red-50 text-red-700 dark:bg-red-950/40 dark:text-red-400'
          : 'border-green-500/30 bg-green-50 text-green-700 dark:bg-green-950/40 dark:text-green-400',
      )}
    >
      <span
        className={cn(
          'h-1.5 w-1.5 rounded-full',
          halted ? 'bg-red-500' : 'animate-pulse-dot bg-green-500',
        )}
      />
      {halted ? 'Halted' : 'Live'}
    </span>
  );
}
