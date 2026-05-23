import * as React from 'react';
import { cn } from '@/lib/cn';

export function Table({
  className,
  ...rest
}: React.HTMLAttributes<HTMLTableElement>): React.ReactElement {
  return (
    <div className="relative w-full overflow-x-auto">
      <table className={cn('w-full text-left text-sm', className)} {...rest} />
    </div>
  );
}

export function THead({
  className,
  ...rest
}: React.HTMLAttributes<HTMLTableSectionElement>): React.ReactElement {
  return (
    <thead
      className={cn(
        'sticky top-0 z-10 bg-neutral-50 text-[11px] font-medium uppercase tracking-[0.06em] text-neutral-500',
        'dark:bg-neutral-900/60 dark:text-neutral-400',
        className,
      )}
      {...rest}
    />
  );
}

export function TBody({
  className,
  ...rest
}: React.HTMLAttributes<HTMLTableSectionElement>): React.ReactElement {
  return <tbody className={cn('divide-y divide-neutral-100 dark:divide-neutral-900', className)} {...rest} />;
}

export function TR({
  className,
  ...rest
}: React.HTMLAttributes<HTMLTableRowElement>): React.ReactElement {
  return (
    <tr
      className={cn(
        'transition-colors duration-150 hover:bg-neutral-50/60 dark:hover:bg-neutral-900/40',
        className,
      )}
      {...rest}
    />
  );
}

export function TH({
  className,
  ...rest
}: React.ThHTMLAttributes<HTMLTableCellElement>): React.ReactElement {
  return (
    <th
      className={cn(
        'border-b border-neutral-200 px-4 py-2.5 text-left font-medium text-neutral-500 dark:border-neutral-800 dark:text-neutral-400',
        className,
      )}
      {...rest}
    />
  );
}

export function TD({
  className,
  ...rest
}: React.TdHTMLAttributes<HTMLTableCellElement>): React.ReactElement {
  return (
    <td
      className={cn('px-4 py-2.5 align-middle text-neutral-900 dark:text-neutral-100', className)}
      {...rest}
    />
  );
}
