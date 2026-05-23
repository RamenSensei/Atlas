import * as React from 'react';
import { cn } from '@/lib/cn';

export interface EmptyProps {
  icon?: React.ReactNode;
  title: string;
  description?: React.ReactNode;
  action?: React.ReactNode;
  className?: string;
  /** Variant tweaks vertical padding. */
  size?: 'sm' | 'md' | 'lg';
}

const SIZE_PADDING: Record<NonNullable<EmptyProps['size']>, string> = {
  sm: 'py-8',
  md: 'py-12',
  lg: 'py-16',
};

export function Empty({
  icon,
  title,
  description,
  action,
  className,
  size = 'md',
}: EmptyProps): React.ReactElement {
  return (
    <div
      className={cn(
        'flex flex-col items-center justify-center px-6 text-center',
        SIZE_PADDING[size],
        className,
      )}
    >
      {icon ? (
        <div className="mb-3 flex h-9 w-9 items-center justify-center rounded-md border border-neutral-200 bg-neutral-50 text-neutral-500 dark:border-neutral-800 dark:bg-neutral-900 dark:text-neutral-400">
          {icon}
        </div>
      ) : null}
      <p className="text-[13px] font-semibold text-neutral-900 dark:text-neutral-100">{title}</p>
      {description ? (
        <p className="mt-1 max-w-md text-[13px] leading-relaxed text-neutral-500 dark:text-neutral-400">
          {description}
        </p>
      ) : null}
      {action ? <div className="mt-4">{action}</div> : null}
    </div>
  );
}
