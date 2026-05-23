import * as React from 'react';
import { cn } from '@/lib/cn';

type Variant = 'default' | 'outline' | 'success' | 'danger' | 'warning' | 'info';

const VARIANT_CLASSES: Record<Variant, string> = {
  default:
    'bg-neutral-100 text-neutral-700 dark:bg-neutral-900 dark:text-neutral-300 border border-transparent',
  outline:
    'bg-transparent text-neutral-700 border border-neutral-200 dark:text-neutral-300 dark:border-neutral-800',
  success:
    'bg-green-50 text-green-700 border border-green-200 dark:bg-green-950/40 dark:text-green-400 dark:border-green-900/60',
  danger:
    'bg-red-50 text-red-700 border border-red-200 dark:bg-red-950/40 dark:text-red-400 dark:border-red-900/60',
  // Warning is neutral with a heavier border — keeps the monochrome rule.
  warning:
    'bg-white text-neutral-900 border border-neutral-900 dark:bg-neutral-950 dark:text-neutral-100 dark:border-neutral-100',
  info: 'bg-neutral-100 text-neutral-700 border border-neutral-200 dark:bg-neutral-900 dark:text-neutral-300 dark:border-neutral-800',
};

export interface BadgeProps extends React.HTMLAttributes<HTMLSpanElement> {
  variant?: Variant;
  monospace?: boolean;
}

export function Badge({
  className,
  variant = 'default',
  monospace,
  ...rest
}: BadgeProps): React.ReactElement {
  return (
    <span
      className={cn(
        'inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-medium uppercase tracking-[0.08em]',
        monospace && 'font-mono tabular tracking-normal text-[11px] normal-case',
        VARIANT_CLASSES[variant],
        className,
      )}
      {...rest}
    />
  );
}
