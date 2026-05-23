import * as React from 'react';
import { cn } from '@/lib/cn';

interface PageHeaderProps {
  title: string;
  subtitle?: React.ReactNode;
  actions?: React.ReactNode;
  /** Pin to top: removes bottom border and pads less. */
  compact?: boolean;
  className?: string;
}

export function PageHeader({
  title,
  subtitle,
  actions,
  compact,
  className,
}: PageHeaderProps): React.ReactElement {
  return (
    <div
      className={cn(
        'flex items-end justify-between gap-4',
        compact ? 'py-2' : 'pb-6',
        className,
      )}
    >
      <div className="min-w-0">
        <h2 className="display text-[24px] font-semibold leading-none tracking-tight text-neutral-900 dark:text-neutral-100 sm:text-[28px]">
          {title}
        </h2>
        {subtitle ? (
          <p className="mt-2 max-w-2xl text-[13.5px] leading-relaxed text-neutral-500 dark:text-neutral-400">
            {subtitle}
          </p>
        ) : null}
      </div>
      {actions ? <div className="flex shrink-0 items-center gap-2">{actions}</div> : null}
    </div>
  );
}
