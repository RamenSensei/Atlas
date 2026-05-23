import * as React from 'react';
import { cn } from '@/lib/cn';
import { Empty } from '@/components/ui/empty';
import { Skeleton } from '@/components/ui/skeleton';
import { Inbox } from 'lucide-react';

export interface Column<T> {
  key: string;
  header: React.ReactNode;
  align?: 'left' | 'right' | 'center';
  className?: string;
  cell: (row: T, idx: number) => React.ReactNode;
  /** Suggest a width via Tailwind class. */
  width?: string;
}

export interface DataTableProps<T> {
  rows: T[];
  columns: Column<T>[];
  isLoading?: boolean;
  rowKey: (row: T, idx: number) => string;
  emptyTitle?: string;
  emptyDescription?: React.ReactNode;
  /** Show a thin divider above. */
  bordered?: boolean;
  className?: string;
  /** Optional click handler — gives a hover affordance. */
  onRowClick?: (row: T, idx: number) => void;
  rowClassName?: (row: T, idx: number) => string | undefined;
  loadingRows?: number;
}

export function DataTable<T>({
  rows,
  columns,
  isLoading,
  rowKey,
  emptyTitle = 'Nothing to show',
  emptyDescription,
  bordered = true,
  className,
  onRowClick,
  rowClassName,
  loadingRows = 6,
}: DataTableProps<T>): React.ReactElement {
  return (
    <div
      className={cn(
        'overflow-hidden rounded-lg bg-white dark:bg-neutral-950',
        bordered && 'border border-neutral-200 dark:border-neutral-800',
        className,
      )}
    >
      <div className="relative w-full overflow-x-auto">
        <table className="w-full text-left text-[13px]">
          <thead>
            <tr className="border-b border-neutral-200 bg-neutral-50/60 text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:border-neutral-800 dark:bg-neutral-900/30 dark:text-neutral-400">
              {columns.map((c) => (
                <th
                  key={c.key}
                  className={cn(
                    'px-4 py-2.5 font-medium',
                    c.align === 'right' && 'text-right',
                    c.align === 'center' && 'text-center',
                    c.width,
                  )}
                >
                  {c.header}
                </th>
              ))}
            </tr>
          </thead>
          <tbody className="divide-y divide-neutral-100 dark:divide-neutral-900">
            {isLoading
              ? Array.from({ length: loadingRows }).map((_, i) => (
                  <tr key={i}>
                    {columns.map((c) => (
                      <td key={c.key} className="px-4 py-2.5">
                        <Skeleton className="h-3.5 w-full max-w-[10rem]" />
                      </td>
                    ))}
                  </tr>
                ))
              : rows.length === 0
              ? null
              : rows.map((row, idx) => (
                  <tr
                    key={rowKey(row, idx)}
                    onClick={onRowClick ? () => onRowClick(row, idx) : undefined}
                    className={cn(
                      'transition-colors duration-150',
                      onRowClick
                        ? 'cursor-pointer hover:bg-neutral-50 dark:hover:bg-neutral-900/40'
                        : 'hover:bg-neutral-50/60 dark:hover:bg-neutral-900/30',
                      rowClassName?.(row, idx),
                    )}
                  >
                    {columns.map((c) => (
                      <td
                        key={c.key}
                        className={cn(
                          'px-4 py-2.5 align-middle text-neutral-900 dark:text-neutral-100',
                          c.align === 'right' && 'text-right',
                          c.align === 'center' && 'text-center',
                          c.className,
                        )}
                      >
                        {c.cell(row, idx)}
                      </td>
                    ))}
                  </tr>
                ))}
          </tbody>
        </table>
      </div>
      {!isLoading && rows.length === 0 ? (
        <Empty icon={<Inbox className="h-4 w-4" />} title={emptyTitle} description={emptyDescription} />
      ) : null}
    </div>
  );
}
